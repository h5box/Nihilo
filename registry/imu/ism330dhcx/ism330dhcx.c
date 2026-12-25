/* ST ISM330DHCX behavioral model after DS13012 Rev 7 (November 2020).
 *
 * Models:
 *   - SPI Mode 0/3 (up to 10 MHz) and I2C (0x6A/0x6B via SDO/SA0, up to 1 MHz) register interface
 *   - WHO_AM_I = 0x6B, SW_RESET / BOOT, BDU, IF_INC, I2C_disable, INT1/INT2 DRDY signaling
 *   - Non-monotonic FS_XL encoding (00=2g, 01=16g, 10=4g, 11=8g) and FS_G / FS_125 / FS_4000
 *   - ODR 1.6..6667 Hz accel & 12.5..6667 Hz gyro, 35 ms gyro turn-on, noise, and 256 LSB/C temp.
 */
#include "imu/six-axis/serial.h"
#include "imu/six-axis/six.h"

enum {
    FUNC_CFG_ACCESS = 0x01,
    PIN_CTRL = 0x02,
    INT1_CTRL = 0x0D,
    INT2_CTRL = 0x0E,
    WHO_AM_I = 0x0F,
    CTRL1_XL = 0x10,
    CTRL2_G = 0x11,
    CTRL3_C = 0x12,
    CTRL4_C = 0x13,
    CTRL5_C = 0x14,
    CTRL6_C = 0x15,
    CTRL7_G = 0x16,
    CTRL8_XL = 0x17,
    CTRL9_XL = 0x18,
    CTRL10_C = 0x19,
    STATUS_REG = 0x1E,
    OUT_TEMP = 0x20,
    OUT_END = 0x2E,
    FIFO_DATA = 0x78,
};

enum { XLDA = 1, GDA = 2, TDA = 4 };
enum { SW_RESET = 1, IF_INC = 4, SIM = 8, PP_OD = 16, H_LACTIVE = 32, BDU = 64, BOOT = 128 };
enum { I2C_DISABLE = 4, INT2_ON_INT1 = 32 };

#define START_UP (10 * NH_MS)   /* Table 3 p. 13: 10 ms boot time */
#define RESET_TIME (50 * NH_US) /* Estimate for soft-reset completion */
#define GYRO_START (35 * NH_MS) /* Table 3 p. 13: 35 ms gyro turn-on time */

typedef struct {
    serial line;
    uint8_t own[128];
    axes accel, gyro;
    int16_t temperature;
    uint8_t status;
    halves words;
    nh_time ready_at;
    uint64_t dice;
} ism330_state;

static void update_pins(nh_part *p, ism330_state *b) {
    const uint8_t *own = b->own;
    bool active_high = !(own[CTRL3_C] & H_LACTIVE);
    bool push_pull = !(own[CTRL3_C] & PP_OD);
    bool one = (own[INT1_CTRL] & b->status & (XLDA | GDA)) != 0;
    bool two = (own[INT2_CTRL] & b->status & (XLDA | GDA)) != 0;
    if (own[CTRL4_C] & INT2_ON_INT1) {
        one = one || two;
        two = false;
    }
    drive_interrupt(p, PIN_INT1, one, active_high, push_pull);
    drive_interrupt(p, PIN_INT2, two, active_high, push_pull);
}

static void step_sensors(nh_part *p, ism330_state *b) {
    uint8_t fresh = (axes_due(p, &b->accel, &b->dice) ? XLDA : 0) | (axes_due(p, &b->gyro, &b->dice) ? GDA : 0);
    if (fresh) {
        b->temperature = motion_word((nh_stimulus(p, STIM_TEMPERATURE) - 25.0) * 256.0);
        b->status |= (uint8_t)(fresh | TDA);
    }
    update_pins(p, b);
    nh_wake_at(p, sooner(b->accel.next, b->gyro.next));
}

static double odr_hz(unsigned code, bool is_accel) {
    static const double ODR[12] = {0, 12.5, 26, 52, 104, 208, 416, 833, 1666, 3332, 6667, 1.6};
    if (code <= 10)
        return ODR[code];
    if (code == 11 && is_accel)
        return ODR[11];
    return 0;
}

static void settle(nh_part *p, ism330_state *b) {
    /* Non-monotonic FS_XL mapping (Table 49 p. 49): 00=2g, 01=16g, 10=4g, 11=8g. */
    static const double XL_MG_LSB[4] = {0.061e-3, 0.488e-3, 0.122e-3, 0.244e-3};
    static const double G_DPS_LSB[4] = {8.75e-3, 17.50e-3, 35.0e-3, 70.0e-3};

    const uint8_t *own = b->own;
    axes *a = &b->accel, *g = &b->gyro;
    double a_was = a->hertz, g_was = g->hertz;

    a->hertz = odr_hz((own[CTRL1_XL] >> 4) & 0x0Fu, true);
    g->hertz = odr_hz((own[CTRL2_G] >> 4) & 0x0Fu, false);

    a->per_unit = 1.0 / XL_MG_LSB[(own[CTRL1_XL] >> 2) & 0x03u];
    double g_lsb = G_DPS_LSB[(own[CTRL2_G] >> 2) & 0x03u];
    if (own[CTRL2_G] & 0x01u)
        g_lsb = 140.0e-3; /* FS_4000 */
    else if (own[CTRL2_G] & 0x02u)
        g_lsb = 4.375e-3; /* FS_125 */
    g->per_unit = 1.0 / g_lsb;

    a->band = a->hertz / 2.0;
    g->band = g->hertz / 2.0;
    for (int i = 0; i < 3; i++) {
        a->density[i] = 60e-6; /* Table 2 p. 10: 60 ug/rtHz HP */
        g->density[i] = 5e-3;  /* Table 2 p. 11: 5 mdps/rtHz HP */
    }
    if (a->hertz != a_was)
        axes_start(p, a, 0);
    if (g->hertz != g_was)
        axes_start(p, g, g_was > 0 ? 0 : GYRO_START);

    /* Table 3 p. 13: 1.2 mA combo HP, 360 uA XL-only HP, 3 uA power-down. */
    double idd = g->hertz > 0 ? 1.2e-3 : a->hertz > 0 ? 360e-6 : 3e-6;
    nh_load(p, PIN_VDD, idd);
}

static void reset_chip(nh_part *p, ism330_state *b, nh_time takes) {
    serial line = b->line;
    uint64_t dice = b->dice;
    *b = (ism330_state){.line = line, .dice = dice, .ready_at = nh_now(p) + takes};
    b->own[PIN_CTRL] = 0x3Fu;
    b->own[WHO_AM_I] = 0x6Bu;
    b->own[CTRL3_C] = IF_INC; /* p. 51: default 0x04 */
    b->accel = (axes){.offset = 0.020, .next = NH_NEVER};
    b->gyro = (axes){.offset = 1.0, .gyro = true, .next = NH_NEVER};
    settle(p, b);
}

static uint8_t read_register(nh_part *p, void *state, int die, uint8_t reg) {
    ism330_state *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at)
        return reg == CTRL3_C ? (IF_INC | SW_RESET) : 0;
    if (reg == STATUS_REG)
        return b->status;
    if (reg >= OUT_TEMP && reg < OUT_END) {
        int word = (reg - OUT_TEMP) / 2;
        const axes *a = word < 4 ? &b->gyro : &b->accel;
        int16_t x = word ? a->data[(word - 1) % 3] : b->temperature;
        return halves_read(&b->words, word, (uint8_t)(reg & 1 ? x >> 8 : x));
    }
    if (reg >= FIFO_DATA)
        nh_fault(p, "ISM330DHCX FIFO read is not modeled");
    return b->own[reg];
}

static void taken(nh_part *p, void *state, int die, uint8_t reg) {
    ism330_state *b = state;
    if (reg < OUT_TEMP || reg >= OUT_END || nh_now(p) < b->ready_at)
        return;
    int word = (reg - OUT_TEMP) / 2;
    halves_taken(&b->words, word, (b->own[CTRL3_C] & BDU) != 0, read_register(p, b, die, (uint8_t)(reg ^ 1)));
    if (reg & 1)
        b->status &= (uint8_t) ~(word == 0 ? TDA : word < 4 ? GDA : XLDA);
    update_pins(p, b);
}

static void write_register(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte) {
    ism330_state *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at) {
        nh_fault(p, "ISM330DHCX register 0x%02x written during startup/reset", (unsigned)reg);
        return;
    }
    if (reg == WHO_AM_I || (reg >= STATUS_REG && reg < 0x50) || reg >= FIFO_DATA)
        return;
    if (reg == CTRL3_C && (byte & (SW_RESET | BOOT))) {
        reset_chip(p, b, (byte & BOOT) ? START_UP : RESET_TIME);
        step_sensors(p, b);
        return;
    }
    if (reg == CTRL3_C && (byte & SIM))
        nh_fault(p, "ISM330DHCX 3-wire SPI (CTRL3_C.SIM) is not modeled");
    b->own[reg] = byte;
    settle(p, b);
    step_sensors(p, b);
}

static uint8_t next_register(void *state, int die, uint8_t reg) {
    (void)die;
    return (((ism330_state *)state)->own[CTRL3_C] & IF_INC) ? (uint8_t)((reg + 1) & 0x7Fu) : reg;
}

static const registers REGISTERS = {read_register, taken, write_register, next_register};
static const wires WIRES = {0, PIN_SCL, PIN_SDA, PIN_SDO_SA0, 0, 100 * NH_NS};

static void power(nh_part *p, void *state, bool on) {
    ism330_state *b = state;
    if (!on) {
        nh_drive(p, PIN_INT1, NH_Z);
        nh_drive(p, PIN_INT2, NH_Z);
        nh_drive(p, PIN_SDO_SA0, NH_Z);
        return;
    }
    b->dice = 0x330d8c01ULL;
    b->line = (serial){0};
    reset_chip(p, b, START_UP);
    if (!nh_level(p, PIN_CS))
        serial_select(p, &b->line, &WIRES, false);
    step_sensors(p, b);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    ism330_state *b = state;
    if (pin == PIN_CS)
        serial_select(p, &b->line, &WIRES, high);
    else if (pin == PIN_SCL)
        serial_clock(p, b, &b->line, &WIRES, &REGISTERS, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    ism330_state *b = state;
    return serial_word(p, b, &b->line, &WIRES, &REGISTERS, port, in, bits);
}

static void wake(nh_part *p, void *state) {
    step_sensors(p, state);
}

static bool i2c_ok(nh_part *p, const ism330_state *b) {
    return nh_level(p, PIN_CS) && !(b->own[CTRL4_C] & I2C_DISABLE);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    ism330_state *b = state;
    (void)port;
    if (!i2c_ok(p, b))
        return false;
    if (nh_level(p, PIN_SDO_SA0)) {
        nh_fault(p, "SDO/SA0 is high: ISM330DHCX answers at 0x6B then, while this part is described with 0x6A");
        return false;
    }
    serial_i2c_start(&b->line, read);
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    ism330_state *b = state;
    (void)port;
    if (!i2c_ok(p, b))
        return false;
    serial_i2c_write(p, b, &b->line, 0, &REGISTERS, byte);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    ism330_state *b = state;
    (void)port;
    return serial_i2c_read(p, b, &b->line, 0, &REGISTERS);
}

const nh_model ism330dhcx_model = {
    .name = "ism330dhcx",
    .state_size = sizeof(ism330_state),
    .power = power,
    .edge = edge,
    .spi = spi,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
