/* ST LSM6DS3TR-C after its datasheet DocID030071, revision 3 (May 2017).
 *
 * Not in here: the FIFO, the self-tests, the embedded functions (steps, tilt, taps, free fall), the
 * sensor hub, the DEN input, SPI with three wires, the high-pass filters, user offsets, the time
 * stamp, the lag of the filters, the tolerance of the data rate, how offset and gain follow the
 * temperature. What a program would miss of it is reported. */
#include "serial.h"
#include "six.h"

enum {
    FUNC_CFG_ACCESS = 0x01,
    FIFO_CTRL5 = 0x0a,
    DRDY_PULSE_CFG = 0x0b,
    INT1_CTRL = 0x0d,
    INT2_CTRL = 0x0e,
    WHO_AM_I = 0x0f,
    CTRL1_XL = 0x10,
    CTRL2_G = 0x11,
    CTRL3_C = 0x12,
    CTRL4_C = 0x13,
    CTRL5_C = 0x14,
    CTRL6_C = 0x15,
    CTRL7_G = 0x16,
    CTRL8_XL = 0x17,
    CTRL10_C = 0x19,
    MASTER_CONFIG = 0x1a,
    STATUS_REG = 0x1e,
    OUT_TEMP = 0x20,
    OUT_G = 0x22,
    OUT_XL = 0x28,
    OUT_END = 0x2e,
    FIFO_DATA = 0x3e,
    TAP_CFG = 0x58,
    X_OFS_USR = 0x73
};
enum { XLDA = 1, GDA = 2, TDA = 4 };
enum { SW_RESET = 1, BLE = 2, IF_INC = 4, SIM = 8, PP_OD = 16, H_LACTIVE = 32, BDU = 64, BOOT = 128 };

/* The datasheet gives no time for either: both are estimates that leave a program room. */
#define START_UP (15 * NH_MS)
#define RESET_TIME (50 * NH_US)
#define GYRO_START (35 * NH_MS)
#define PULSE (75 * NH_US)

typedef struct lsm6ds3 {
    serial line;
    uint8_t own[128];
    axes accel, gyro;
    int16_t temperature;
    uint8_t status, pulse;
    uint8_t held[7]; /* BDU: the other byte of a word of which one has been read */
    uint8_t half;    /* a bit for each word: that is so */
    nh_time ready_at, pulse_ends;
    uint64_t dice;
} lsm6ds3;

static void pins(nh_part *p, lsm6ds3 *b) {
    const uint8_t *own = b->own;
    uint8_t now = own[DRDY_PULSE_CFG] >> 7 ? b->pulse : b->status;
    bool one = own[INT1_CTRL] & now & (XLDA | GDA), two = own[INT2_CTRL] & now;
    if (own[CTRL4_C] & 32)
        one = one || two, two = false;
    drive_interrupt(p, PIN_INT1, one, !(own[CTRL3_C] & H_LACTIVE), !(own[CTRL3_C] & PP_OD));
    drive_interrupt(p, PIN_INT2, two, !(own[CTRL3_C] & H_LACTIVE), !(own[CTRL3_C] & PP_OD));
}

static void go_on(nh_part *p, lsm6ds3 *b) {
    if (b->pulse_ends <= nh_now(p)) {
        b->pulse_ends = NH_NEVER;
        b->pulse = 0;
    }
    uint8_t fresh = (axes_due(p, &b->accel, &b->dice) ? XLDA : 0) | (axes_due(p, &b->gyro, &b->dice) ? GDA : 0);
    if (fresh) {
        b->temperature = motion_word((nh_stimulus(p, STIM_TEMPERATURE) - 25) * 256);
        b->status |= fresh | TDA;
        b->pulse |= fresh | TDA;
        b->pulse_ends = nh_now(p) + PULSE;
    }
    pins(p, b);
    nh_wake_at(p, sooner(b->pulse_ends, sooner(b->accel.next, b->gyro.next)));
}

/* Tables 52 and 55. */
static double rate(nh_part *p, int code, bool accel, bool low_power) {
    static const double RATE[11] = {0, 12.5, 26, 52, 104, 208, 416, 833, 1660, 3330, 6660};
    if (code <= 10)
        return RATE[code];
    if (accel && code == 11)
        return low_power ? 1.6 : 12.5;
    nh_fault(p, "the program sets a data rate that the datasheet does not allow");
    return 0;
}

static void settle(nh_part *p, lsm6ds3 *b) {
    const uint8_t *own = b->own;
    axes *a = &b->accel, *g = &b->gyro;
    double a_was = a->hertz, g_was = g->hertz;
    a->hertz = rate(p, own[CTRL1_XL] >> 4, true, own[CTRL6_C] >> 4 & 1);
    g->hertz = own[CTRL4_C] & 64 ? 0 : rate(p, own[CTRL2_G] >> 4, false, false);
    static const uint8_t ACCEL_SHIFT[4] = {0, 3, 1, 2};
    a->per_unit = 1 / (0.061e-3 * (1 << ACCEL_SHIFT[own[CTRL1_XL] >> 2 & 3]));
    g->per_unit = own[CTRL2_G] & 2 ? 1 / 4.375e-3 : 1 / (8.75e-3 * (1 << (own[CTRL2_G] >> 2 & 3)));
    for (int i = 0; i < 3; i++)
        a->density[i] = (own[CTRL1_XL] >> 2 & 3) == 1 ? 130e-6 : 90e-6;
    static const double LPF2[4] = {50, 100, 9, 400};
    a->band = a->hertz / (own[CTRL8_XL] >> 7 ? LPF2[own[CTRL8_XL] >> 5 & 3] : own[CTRL1_XL] & 2 ? 4 : 2);
    /* The second filter of the gyroscope lets pass what the rate can carry. */
    static const uint16_t FTYPE[4][4] = {
        {245, 315, 343, 351}, {195, 224, 234, 237}, {155, 168, 172, 173}, {293, 505, 925, 937}};
    int fast = (own[CTRL2_G] >> 4) - 7;
    g->band = g->hertz / 2;
    if (own[CTRL4_C] & 2)
        g->band = fmin(g->band, FTYPE[own[CTRL6_C] & 3][fast < 0 ? 0 : fast & 3]);
    if (a->hertz != a_was)
        axes_start(p, a, 0);
    if (g->hertz != g_was)
        axes_start(p, g, g_was > 0 ? 0 : GYRO_START);
    double load = a->hertz > 0 ? (a->hertz < 1600 ? 150e-6 : 160e-6) : 3e-6;
    nh_load(p, PIN_VDD, g->hertz > 0 ? 0.90e-3 : load);
}

static void reset(nh_part *p, lsm6ds3 *b, nh_time takes) {
    serial line = b->line;
    uint64_t dice = b->dice;
    *b = (lsm6ds3){.line = line, .dice = dice, .ready_at = nh_now(p) + takes, .pulse_ends = NH_NEVER};
    b->own[WHO_AM_I] = 0x6a;
    b->own[CTRL3_C] = IF_INC;
    b->accel = (axes){.offset = 0.040, .next = NH_NEVER};
    b->gyro = (axes){.offset = 3, .density = {5e-3, 5e-3, 5e-3}, .gyro = true, .next = NH_NEVER};
    settle(p, b);
}

/* ------------------------------------------------------------------ registers */

static uint8_t read_register(nh_part *p, void *state, int die, uint8_t reg) {
    lsm6ds3 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at)
        return reg == CTRL3_C ? IF_INC | SW_RESET : 0;
    if (reg == STATUS_REG)
        return b->status;
    if (reg >= OUT_TEMP && reg < OUT_END) {
        int word = (reg - OUT_TEMP) / 2;
        const axes *a = word < 4 ? &b->gyro : &b->accel;
        int16_t x = word ? a->data[(word - 1) % 3] : b->temperature;
        if (b->half >> word & 1)
            return b->held[word];
        return (uint8_t)((reg & 1) == !(b->own[CTRL3_C] & BLE) ? x >> 8 : x);
    }
    if (reg == FIFO_DATA || reg == FIFO_DATA + 1)
        nh_fault(p, "the program reads the FIFO: this model has none");
    return b->own[reg];
}

static void taken(nh_part *p, void *state, int die, uint8_t reg) {
    lsm6ds3 *b = state;
    if (reg < OUT_TEMP || reg >= OUT_END || nh_now(p) < b->ready_at)
        return;
    int word = (reg - OUT_TEMP) / 2;
    if (b->half >> word & 1) {
        b->half &= (uint8_t) ~(1 << word);
    } else if (b->own[CTRL3_C] & BDU) {
        b->held[word] = read_register(p, b, die, reg ^ 1);
        b->half |= (uint8_t)(1 << word);
    }
    /* 9.9: the flag falls "only after output data have been read": here with the upper byte. */
    if (reg & 1)
        b->status &= (uint8_t) ~(word == 0 ? TDA : word < 4 ? GDA : XLDA);
    pins(p, b);
}

static void write_register(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte) {
    lsm6ds3 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at) {
        nh_fault(p, "the program writes register 0x%02x while the chip starts or resets", reg);
        return;
    }
    if (reg == WHO_AM_I || (reg > MASTER_CONFIG && reg < TAP_CFG))
        return;
    if (reg == CTRL3_C && byte & (SW_RESET | BOOT)) {
        reset(p, b, byte & BOOT ? START_UP : RESET_TIME);
        go_on(p, b);
        return;
    }
    if ((reg == FIFO_CTRL5 && byte & 7) || (reg == CTRL5_C && byte & 15) || (reg == CTRL10_C && byte) ||
        (reg == MASTER_CONFIG && byte) || (reg == FUNC_CFG_ACCESS && byte) || (reg == TAP_CFG && byte & 0xfe) ||
        (reg == CTRL6_C && byte >> 5) || (reg == CTRL7_G && byte & 64) || (reg == CTRL8_XL && byte & 0x14) ||
        (reg == CTRL3_C && byte & SIM) || (reg >= X_OFS_USR && byte) || (reg == CTRL5_C && byte >> 5))
        nh_fault(p, "the program writes 0x%02x into register 0x%02x: this model lacks what that turns on", byte, reg);
    b->own[reg] = byte;
    settle(p, b);
    go_on(p, b);
}

static uint8_t next_register(void *state, int die, uint8_t reg) {
    (void)die;
    return ((lsm6ds3 *)state)->own[CTRL3_C] & IF_INC ? (reg + 1) & 127 : reg;
}

static const registers REGISTERS = {read_register, taken, write_register, next_register};
static const wires WIRES = {0, PIN_SCL, PIN_SDA, PIN_SDO_SA0, 0, 100 * NH_NS};

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    reset(p, state, START_UP);
    go_on(p, state);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    lsm6ds3 *b = state;
    if (pin == PIN_CS)
        serial_select(p, &b->line, &WIRES, high);
    if (pin == PIN_SCL)
        serial_clock(p, b, &b->line, &WIRES, &REGISTERS, high);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    lsm6ds3 *b = state;
    (void)port;
    if (!nh_level(p, PIN_CS) || b->own[CTRL4_C] & 4)
        return false;
    if (nh_level(p, PIN_SDO_SA0)) {
        nh_fault(p, "SA0 is high: it answers at 0x6B then, and this part is described with 0x6A");
        return false;
    }
    serial_i2c_start(&b->line, read);
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    serial_i2c_write(p, state, &((lsm6ds3 *)state)->line, 0, &REGISTERS, byte);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return serial_i2c_read(p, state, &((lsm6ds3 *)state)->line, 0, &REGISTERS);
}

const nh_model lsm6ds3_model = {
    .name = "lsm6ds3",
    .state_size = sizeof(lsm6ds3),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
