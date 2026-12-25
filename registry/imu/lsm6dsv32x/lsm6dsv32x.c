/* ST LSM6DSV32X behavioral model after DS13511 Rev 2 (February 2024).
 *
 * Models:
 *   - SPI Mode 0/3 (up to 10 MHz) and I2C (0x6A/0x6B via SDO/SA0, up to 1 MHz)
 *   - WHO_AM_I = 0x70, CTRL3 default 0x44 (BDU|IF_INC), CTRL8 default 0x08 (bit 3 fixed 1, Table 67)
 *   - High-impact +/-4 / +/-8 / +/-16 / +/-32 g accelerometer (0.122..0.976 mg/LSB, Table 3 p. 12)
 *   - +/-125..+/-4000 dps gyroscope (4.375..140 mdps/LSB), 40 ms gyro turn-on, and 256 LSB/C temp.
 */
#include "imu/six-axis/serial.h"
#include "imu/six-axis/six.h"

enum {
    FUNC_CFG_ACCESS = 0x01,
    PIN_CTRL = 0x02,
    IF_CFG = 0x03,
    INT1_CTRL = 0x0D,
    INT2_CTRL = 0x0E,
    WHO_AM_I = 0x0F,
    CTRL1 = 0x10,
    CTRL2 = 0x11,
    CTRL3 = 0x12,
    CTRL4 = 0x13,
    CTRL5 = 0x14,
    CTRL6 = 0x15,
    CTRL7 = 0x16,
    CTRL8 = 0x17,
    CTRL9 = 0x18,
    STATUS_REG = 0x1E,
    OUT_TEMP = 0x20,
    OUT_END = 0x2E,
    FIFO_DATA = 0x78,
};

enum { XLDA = 1, GDA = 2, TDA = 4 };
enum { SW_RESET = 1, IF_INC = 4, BDU = 64, BOOT = 128, SW_POR = 4 };
enum { I2C_OFF = 1, PP_OD = 8, H_LACTIVE = 16, INT2_ON_INT1 = 16 };

#define START_UP (15 * NH_MS)   /* Estimate for power-on / boot time */
#define RESET_TIME (50 * NH_US) /* Estimate for soft-reset completion */
#define GYRO_START (40 * NH_MS) /* Table 4 p. 14: 40 ms typ gyro turn-on */

typedef struct {
    serial line;
    uint8_t own[128];
    axes accel, gyro;
    int16_t temperature;
    uint8_t status;
    halves words;
    nh_time ready_at;
    uint64_t dice;
} lsm32_state;

static void update_pins(nh_part *p, lsm32_state *b) {
    const uint8_t *own = b->own;
    bool active_high = !(own[IF_CFG] & H_LACTIVE);
    bool push_pull = !(own[IF_CFG] & PP_OD);
    bool one = (own[INT1_CTRL] & b->status & (XLDA | GDA)) != 0;
    bool two = (own[INT2_CTRL] & b->status & (XLDA | GDA)) != 0;
    if (own[CTRL4] & INT2_ON_INT1) {
        one = one || two;
        two = false;
    }
    drive_interrupt(p, PIN_INT1, one, active_high, push_pull);
    drive_interrupt(p, PIN_INT2, two, active_high, push_pull);
}

static void step_sensors(nh_part *p, lsm32_state *b) {
    uint8_t fresh = (axes_due(p, &b->accel, &b->dice) ? XLDA : 0) | (axes_due(p, &b->gyro, &b->dice) ? GDA : 0);
    if (fresh) {
        b->temperature = motion_word((nh_stimulus(p, STIM_TEMPERATURE) - 25.0) * 256.0);
        b->status |= (uint8_t)(fresh | TDA);
    }
    update_pins(p, b);
    nh_wake_at(p, sooner(b->accel.next, b->gyro.next));
}

static double odr_hz(unsigned code, bool is_accel) {
    static const double RATE[13] = {0, 1.875, 7.5, 15, 30, 60, 120, 240, 480, 960, 1920, 3840, 7680};
    if (code == 0 || code > 12)
        return 0;
    if (code == 1 && !is_accel)
        return 0;
    return RATE[code];
}

static void settle(nh_part *p, lsm32_state *b) {
    const uint8_t *own = b->own;
    axes *a = &b->accel, *g = &b->gyro;
    double a_was = a->hertz, g_was = g->hertz;

    a->hertz = odr_hz(own[CTRL1] & 0x0Fu, true);
    g->hertz = ((own[CTRL2] >> 4) & 7u) == 4u ? 0.0 : odr_hz(own[CTRL2] & 0x0Fu, false);

    /* Table 3 p. 12 & Table 68 p. 68: FS_XL = 00(4g:0.122), 01(8g:0.244), 10(16g:0.488), 11(32g:0.976 mg/LSB). */
    a->per_unit = 1.0 / (0.122e-3 * (1 << (own[CTRL8] & 3u)));

    unsigned range = own[CTRL6] & 0x0Fu;
    if (range > 4u && range != 12u)
        nh_fault(p, "LSM6DSV32X CTRL6 FS_G=0x%x is invalid in DS13511", range);
    g->per_unit = 1.0 / (4.375e-3 * (1 << (range == 12u ? 5u : range < 5u ? range : 4u)));

    a->band = a->hertz / 2.0;
    g->band = g->hertz / 2.0;
    unsigned a_mode = (own[CTRL1] >> 4) & 7u;
    double a_dens = a_mode == 7u ? 130e-6 : 80e-6; /* Table 3 p. 12: 80 ug/rtHz HP, 130 ug/rtHz Normal */
    for (int i = 0; i < 3; i++) {
        a->density[i] = a_dens;
        g->density[i] = 2.8e-3; /* Table 3 p. 12: 2.8 mdps/rtHz HP */
    }
    if (a->hertz != a_was)
        axes_start(p, a, 0);
    if (g->hertz != g_was)
        axes_start(p, g, g_was > 0 ? 0 : GYRO_START);

    /* Table 4 p. 14: 0.65 mA combo HP, 190 uA XL HP, 3 uA power-down. */
    double idd = g->hertz > 0 ? 0.65e-3 : a->hertz > 0 ? 190e-6 : 3e-6;
    nh_load(p, PIN_VDD, idd);
}

static void reset_chip(nh_part *p, lsm32_state *b, nh_time takes, bool all) {
    serial line = b->line;
    uint64_t dice = b->dice;
    uint8_t pin_ctrl = all ? 0x23u : b->own[PIN_CTRL];
    uint8_t if_cfg = all ? 0x00u : b->own[IF_CFG];
    *b = (lsm32_state){.line = line, .dice = dice, .ready_at = nh_now(p) + takes};
    b->own[PIN_CTRL] = pin_ctrl;
    b->own[IF_CFG] = if_cfg;
    b->own[WHO_AM_I] = 0x70u;
    b->own[CTRL3] = IF_INC | BDU; /* 0x44 default */
    b->own[CTRL8] = 0x08u;        /* Table 67: bit 3 fixed 1 */
    b->accel = (axes){.offset = 0.020, .next = NH_NEVER};
    b->gyro = (axes){.offset = 1.0, .gyro = true, .next = NH_NEVER};
    settle(p, b);
}

static uint8_t read_register(nh_part *p, void *state, int die, uint8_t reg) {
    lsm32_state *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at)
        return reg == CTRL3 ? (IF_INC | BDU | SW_RESET) : 0;
    if (reg == STATUS_REG)
        return b->status;
    if (reg >= OUT_TEMP && reg < OUT_END) {
        int word = (reg - OUT_TEMP) / 2;
        const axes *a = word < 4 ? &b->gyro : &b->accel;
        int16_t x = word ? a->data[(word - 1) % 3] : b->temperature;
        return halves_read(&b->words, word, (uint8_t)(reg & 1 ? x >> 8 : x));
    }
    if (reg >= FIFO_DATA)
        nh_fault(p, "LSM6DSV32X FIFO read is not modeled");
    return b->own[reg];
}

static void taken(nh_part *p, void *state, int die, uint8_t reg) {
    lsm32_state *b = state;
    if (reg < OUT_TEMP || reg >= OUT_END || nh_now(p) < b->ready_at)
        return;
    int word = (reg - OUT_TEMP) / 2;
    halves_taken(&b->words, word, (b->own[CTRL3] & BDU) != 0, read_register(p, b, die, (uint8_t)(reg ^ 1)));
    if (reg & 1)
        b->status &= (uint8_t) ~(word == 0 ? TDA : word < 4 ? GDA : XLDA);
    update_pins(p, b);
}

static void write_register(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte) {
    lsm32_state *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at) {
        nh_fault(p, "LSM6DSV32X register 0x%02x written during startup/reset", (unsigned)reg);
        return;
    }
    if (reg == WHO_AM_I || (reg >= STATUS_REG && reg < 0x50) || reg >= FIFO_DATA)
        return;
    bool all = (reg == FUNC_CFG_ACCESS && (byte & SW_POR)) || (reg == CTRL3 && (byte & BOOT));
    if (all || (reg == CTRL3 && (byte & SW_RESET))) {
        reset_chip(p, b, all ? START_UP : RESET_TIME, all);
        step_sensors(p, b);
        return;
    }
    if (reg == CTRL8 && ((byte & 0x10u) != 0u || (byte & 0x08u) == 0u))
        nh_fault(p, "LSM6DSV32X CTRL8 (0x%02x) violates Table 67: bit 4 must be 0 and bit 3 must be 1", (unsigned)byte);
    b->own[reg] = byte;
    settle(p, b);
    step_sensors(p, b);
}

static uint8_t next_register(void *state, int die, uint8_t reg) {
    (void)die;
    return (((lsm32_state *)state)->own[CTRL3] & IF_INC) ? (uint8_t)((reg + 1) & 0x7Fu) : reg;
}

static const registers REGISTERS = {read_register, taken, write_register, next_register};
static const wires WIRES = {0, PIN_SCL, PIN_SDA, PIN_SDO_SA0, 0, 100 * NH_NS};

static void power(nh_part *p, void *state, bool on) {
    lsm32_state *b = state;
    if (!on) {
        nh_drive(p, PIN_INT1, NH_Z);
        nh_drive(p, PIN_INT2, NH_Z);
        nh_drive(p, PIN_SDO_SA0, NH_Z);
        return;
    }
    nh_pull(p, PIN_CS, NH_HIGH);
    nh_pull(p, PIN_OCS_AUX, NH_HIGH);
    b->dice = 0x6d532001ULL;
    b->line = (serial){0};
    reset_chip(p, b, START_UP, true);
    if (!nh_level(p, PIN_CS))
        serial_select(p, &b->line, &WIRES, false);
    step_sensors(p, b);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    lsm32_state *b = state;
    if (pin == PIN_CS)
        serial_select(p, &b->line, &WIRES, high);
    else if (pin == PIN_SCL)
        serial_clock(p, b, &b->line, &WIRES, &REGISTERS, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    lsm32_state *b = state;
    return serial_word(p, b, &b->line, &WIRES, &REGISTERS, port, in, bits);
}

static void wake(nh_part *p, void *state) {
    step_sensors(p, state);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    lsm32_state *b = state;
    (void)port;
    if (!nh_level(p, PIN_CS) || (b->own[IF_CFG] & I2C_OFF))
        return false;
    if (nh_level(p, PIN_SDO_SA0)) {
        nh_fault(p, "SDO/SA0 is high: LSM6DSV32X answers at 0x6B then, while this part is described with 0x6A");
        return false;
    }
    serial_i2c_start(&b->line, read);
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    serial_i2c_write(p, state, &((lsm32_state *)state)->line, 0, &REGISTERS, byte);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return serial_i2c_read(p, state, &((lsm32_state *)state)->line, 0, &REGISTERS);
}

const nh_model lsm6dsv32x_model = {
    .name = "lsm6dsv32x",
    .state_size = sizeof(lsm32_state),
    .power = power,
    .edge = edge,
    .spi = spi,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
