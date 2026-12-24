/* ST LSM6DSV16X after its datasheet DS13510, revision 4 (May 2023).
 *
 * Not in here: the fusion of both sensors, the FIFO, the self-tests, the embedded functions (state
 * machines, learned trees, steps, taps, free fall), the second channel, the chains for cameras, the
 * sensor hub, Qvar, rates of high accuracy other than the first set, rates led by INT2, SPI with three
 * wires, I3C, the high-pass filter, user offsets, the time stamp, the lag of the filters, the tolerance
 * of the data rate, how offset and gain follow the temperature. What a program would miss of it is
 * reported. */
#include "serial.h"
#include "six.h"

enum { FUNC_CFG_ACCESS = 1, PIN_CTRL, IF_CFG, INT1_CTRL = 0x0d, INT2_CTRL };
enum { WHO_AM_I = 0x0f, CTRL1, CTRL2, CTRL3, CTRL4, CTRL5, CTRL6, CTRL7, CTRL8, CTRL9, CTRL_STATUS = 0x1a };
enum { STATUS_REG = 0x1e, OUT_TEMP = 0x20, OUT_END = 0x2e, FUNCTIONS_ENABLE = 0x50 };
enum { FIFO_DATA = 0x78 };
enum { XLDA = 1, GDA = 2, TDA = 4 };
enum { SW_RESET = 1, IF_INC = 4, BDU = 64, BOOT = 128, SW_POR = 4 };
enum { I2C_OFF = 1, PP_OD = 8, H_LACTIVE = 16, DRDY_PULSED = 2, DRDY_TEMP = 4, INT2_ON_INT1 = 16 };
enum { HIGH_PERFORMANCE, HIGH_ACCURACY, TRIGGERED = 3, LOW_POWER, G_LOW_POWER, NORMAL = 7 };

/* The datasheet gives no time for either: both are estimates that leave a program room. */
#define START_UP (15 * NH_MS)
#define RESET_TIME (50 * NH_US)
#define GYRO_START (30 * NH_MS)
#define PULSE (65 * NH_US)

typedef struct lsm6dsv {
    serial line;
    uint8_t own[128];
    axes accel, gyro;
    int16_t temperature;
    uint8_t status, pulse;
    halves words;
    nh_time ready_at, pulse_ends;
    uint64_t dice;
} lsm6dsv;

static void pins(nh_part *p, lsm6dsv *b) {
    const uint8_t *own = b->own;
    uint8_t now = own[CTRL4] & DRDY_PULSED ? b->pulse : b->status;
    bool warm = own[CTRL4] & DRDY_TEMP && now & TDA, moved = own[CTRL4] & INT2_ON_INT1;
    bool one = own[INT1_CTRL] & now & (XLDA | GDA), two = own[INT2_CTRL] & now & (XLDA | GDA);
    drive_interrupt(p, PIN_INT1, one || (warm && moved), !(own[IF_CFG] & H_LACTIVE), !(own[IF_CFG] & PP_OD));
    drive_interrupt(p, PIN_INT2, two || (warm && !moved), !(own[IF_CFG] & H_LACTIVE), !(own[IF_CFG] & PP_OD));
}

static void go_on(nh_part *p, lsm6dsv *b) {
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

/* Tables 51 to 55: which rate goes with which mode. */
static double rate(nh_part *p, unsigned code, unsigned mode, bool accel) {
    static const double RATE[13] = {0, 1.875, 7.5, 15, 30, 60, 120, 240, 480, 960, 1920, 3840, 7680};
    unsigned low = accel ? 3 : 2, high = 12;
    if (!code)
        return 0;
    if (mode == HIGH_PERFORMANCE)
        low = 2;
    if (mode == HIGH_ACCURACY)
        low = 3;
    if (accel ? mode >= LOW_POWER && mode < NORMAL : mode == G_LOW_POWER)
        high = 7;
    if (accel && mode == NORMAL)
        low = 2, high = 10;
    bool known = accel ? mode != 2 : mode < 6 && mode != 2;
    bool slowest = accel && code == 1 && high == 7;
    if (mode == TRIGGERED)
        nh_fault(p, "a data rate led by INT2 is not in this model");
    else if (!known || !(slowest || (code >= low && code <= high)))
        nh_fault(p, "CTRL%d asks for a data rate that the datasheet does not allow in this mode", accel ? 1 : 2);
    else
        return RATE[code];
    return 0;
}

static double accel_current(double hertz, unsigned mode) {
    if (mode < LOW_POWER)
        return 190e-6;
    if (mode == NORMAL)
        return 100e-6;
    /* Table 4 has two rates of the first and the second mode: a line through them. The third, which it
     * leaves out, takes as much again as the second takes above the first. All that is an estimate. */
    static const double AT[3][2] = {{4e-6, 17e-6}, {4.2e-6, 20e-6}, {4.4e-6, 23e-6}};
    const double *at = AT[mode - LOW_POWER];
    return at[0] + (at[1] - at[0]) * (hertz - 1.875) / (60 - 1.875);
}

static void settle(nh_part *p, lsm6dsv *b) {
    static const uint8_t DIVIDER[6] = {4, 10, 20, 45, 100, 200};
    static const double LOW_BAND[3] = {2300, 912, 431}, LOW_NOISE[3] = {2.3e-3, 1.8e-3, 1.2e-3};
    /* Table 21 for the rates from 7.5 Hz on, and table 64 for those from 60 Hz on. */
    static const double LPF2[11] = {3.4, 6.6, 13.0, 24.6, 49.4, 96, 187, 342, 491, 528, 537};
    static const double LPF1[8][8] = {
        {24.6, 49.4, 96, 175, 241, 273, 280, 281},        {24.6, 49.4, 96, 157, 195, 210, 213, 213},
        {24.6, 49.4, 96, 131, 149, 155, 156, 156},        {24.6, 49.4, 96, 188, 310, 387, 403, 407},
        {24.6, 49.4, 78.4, 94, 100, 101, 102, 102},       {24.6, 42.6, 53, 56.7, 57.9, 58.2, 58.3, 58},
        {18.0, 24.2, 27.3, 28.4, 28.7, 28.8, 28.8, 28.8}, {12.1, 13.6, 14.2, 14.3, 14.4, 14.4, 14.4, 14.4}};
    const uint8_t *own = b->own;
    axes *a = &b->accel, *g = &b->gyro;
    double a_was = a->hertz, g_was = g->hertz;
    unsigned a_mode = own[CTRL1] >> 4 & 7, g_mode = own[CTRL2] >> 4 & 7, code = own[CTRL2] & 15;
    unsigned range = own[CTRL6] & 15, cut = own[CTRL8] >> 5;
    a->hertz = rate(p, own[CTRL1] & 15, a_mode, true);
    g->hertz = g_mode == LOW_POWER ? 0 : rate(p, code, g_mode, false); /* 4 is its sleep */
    a->per_unit = 1 / (0.061e-3 * (1 << (own[CTRL8] & 3)));
    if (range > 4 && range != 12)
        nh_fault(p, "CTRL6 asks for a range that the datasheet does not have");
    g->per_unit = 1 / (4.375e-3 * (1 << (range == 12 ? 5 : range < 5 ? range : 4)));
    bool saves = a_mode >= LOW_POWER && a_mode < NORMAL;
    a->band = saves ? LOW_BAND[a_mode - LOW_POWER] : a->hertz / 2;
    double density = saves ? LOW_NOISE[a_mode - LOW_POWER] / sqrt(a->band) : a_mode == NORMAL ? 100e-6 : 60e-6;
    if (own[CTRL9] & 8)
        a->band = fmin(a->band, a->hertz / (cut < 6 ? DIVIDER[cut] : cut == 6 ? 400 : 800));
    if (g->hertz > 0) {
        g->band = LPF2[code - 2];
        if (own[CTRL7] & 1 && g_mode != G_LOW_POWER && code >= 5)
            g->band = LPF1[own[CTRL6] >> 4 & 7][code - 5];
    }
    for (int i = 0; i < 3; i++) {
        a->density[i] = density;
        g->density[i] = g_mode == G_LOW_POWER && g->band > 0 ? 60e-3 / sqrt(g->band) : 2.8e-3;
    }
    if (a->hertz != a_was)
        axes_start(p, a, 0);
    if (g->hertz != g_was)
        axes_start(p, g, g_was > 0 ? 0 : GYRO_START);
    /* Table 4 knows the gyroscope only beside the accelerometer. */
    nh_load(p, PIN_VDD, g->hertz > 0 ? 0.65e-3 : a->hertz > 0 ? accel_current(a->hertz, a_mode) : 2.6e-6);
}

static void reset(nh_part *p, lsm6dsv *b, nh_time takes, bool all) {
    serial line = b->line;
    uint64_t dice = b->dice;
    uint8_t pin_ctrl = all ? 0x23 : b->own[PIN_CTRL], if_cfg = all ? 0 : b->own[IF_CFG];
    *b = (lsm6dsv){.line = line, .dice = dice, .ready_at = nh_now(p) + takes, .pulse_ends = NH_NEVER};
    b->own[PIN_CTRL] = pin_ctrl;
    b->own[IF_CFG] = if_cfg;
    b->own[WHO_AM_I] = 0x70;
    b->own[CTRL3] = IF_INC | BDU;
    b->accel = (axes){.offset = 0.012, .next = NH_NEVER};
    b->gyro = (axes){.offset = 1, .gyro = true, .next = NH_NEVER};
    settle(p, b);
}

/* ------------------------------------------------------------------ registers */

static uint8_t read_register(nh_part *p, void *state, int die, uint8_t reg) {
    lsm6dsv *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at)
        return reg == CTRL3 ? IF_INC | BDU | SW_RESET : 0;
    if (reg == STATUS_REG)
        return b->status;
    if (reg >= OUT_TEMP && reg < OUT_END) {
        int word = (reg - OUT_TEMP) / 2;
        const axes *a = word < 4 ? &b->gyro : &b->accel;
        int16_t x = word ? a->data[(word - 1) % 3] : b->temperature;
        return halves_read(&b->words, word, (uint8_t)(reg & 1 ? x >> 8 : x));
    }
    if (reg >= FIFO_DATA)
        nh_fault(p, "the program reads the FIFO: this model has none");
    return b->own[reg];
}

static void taken(nh_part *p, void *state, int die, uint8_t reg) {
    lsm6dsv *b = state;
    if (reg < OUT_TEMP || reg >= OUT_END || nh_now(p) < b->ready_at)
        return;
    int word = (reg - OUT_TEMP) / 2;
    halves_taken(&b->words, word, b->own[CTRL3] & BDU, read_register(p, b, die, reg ^ 1));
    if (reg & 1) /* table 59: "only after the higher part ... has been read" */
        b->status &= (uint8_t) ~(word == 0 ? TDA : word < 4 ? GDA : XLDA);
    pins(p, b);
}

/* Bits that turn on what this model lacks, or that the datasheet wants to be 0. */
static uint8_t lacks(uint8_t reg) {
    switch (reg) {
    case FUNC_CFG_ACCESS:
        return 0xfb;
    case IF_CFG:
        return 0xe6;
    case INT1_CTRL:
    case INT2_CTRL:
        return 0xfc;
    case CTRL1:
    case CTRL2:
    case CTRL6:
        return 0x80;
    case CTRL3:
        return 0x3a;
    case CTRL4:
        return 0xe1;
    case CTRL7:
        return 0xfe;
    case CTRL8:
        return 0x14;
    case CTRL9:
        return 0xd5;
    }
    bool harmless = reg == PIN_CTRL || reg == CTRL5;
    return harmless ? 0 : 0xff;
}

static void write_register(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte) {
    lsm6dsv *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at) {
        nh_fault(p, "the program writes register 0x%02x while the chip starts or resets", reg);
        return;
    }
    if (reg == WHO_AM_I || (reg >= CTRL_STATUS && reg < FUNCTIONS_ENABLE) || reg >= FIFO_DATA)
        return;
    bool all = (reg == FUNC_CFG_ACCESS && byte & SW_POR) || (reg == CTRL3 && byte & BOOT);
    if (all || (reg == CTRL3 && byte & SW_RESET)) {
        reset(p, b, all ? START_UP : RESET_TIME, all);
        go_on(p, b);
        return;
    }
    if (byte & lacks(reg))
        nh_fault(p, "the program writes 0x%02x into register 0x%02x: this model lacks what that turns on", byte, reg);
    b->own[reg] = byte;
    settle(p, b);
    go_on(p, b);
}

static uint8_t next_register(void *state, int die, uint8_t reg) {
    (void)die;
    return ((lsm6dsv *)state)->own[CTRL3] & IF_INC ? (reg + 1) & 127 : reg;
}

static const registers REGISTERS = {read_register, taken, write_register, next_register};
static const wires WIRES = {0, PIN_SCL, PIN_SDA, PIN_SDO_SA0, 0, 100 * NH_NS};

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_pull(p, PIN_CS, NH_HIGH);
    nh_pull(p, PIN_OCS_AUX, NH_HIGH);
    reset(p, state, START_UP, true);
    go_on(p, state);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    lsm6dsv *b = state;
    if (pin == PIN_CS)
        serial_select(p, &b->line, &WIRES, high);
    if (pin == PIN_SCL)
        serial_clock(p, b, &b->line, &WIRES, &REGISTERS, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    return serial_word(p, state, &((lsm6dsv *)state)->line, &WIRES, &REGISTERS, port, in, bits);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    lsm6dsv *b = state;
    (void)port;
    if (!nh_level(p, PIN_CS) || b->own[IF_CFG] & I2C_OFF)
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
    serial_i2c_write(p, state, &((lsm6dsv *)state)->line, 0, &REGISTERS, byte);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return serial_i2c_read(p, state, &((lsm6dsv *)state)->line, 0, &REGISTERS);
}

const nh_model lsm6dsv_model = {
    .name = "lsm6dsv",
    .state_size = sizeof(lsm6dsv),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
