/* ST LIS2DW12 after its datasheet DocID029682, revision 4 (September 2017): three axes of
 * acceleration, without a gyroscope.
 *
 * Not in here: the FIFO, the self-test, the motion functions, offsets that the user sets, the
 * high-pass filter, a conversion started at INT2, SPI with three wires, the samples to be thrown away
 * after a change of the rate, the tolerance of the rate, how offset and gain follow the temperature.
 * What a program would miss of it is reported. */
#include "motion.h"
#include "serial.h"

enum { OUT_T_L = 0x0d, OUT_T_H, WHO_AM_I };
enum { CTRL1 = 0x20, CTRL2, CTRL3, CTRL4, CTRL5, CTRL6, OUT_T, STATUS, OUT, OUT_END = 0x2e };
enum { FIFO_CTRL = 0x2e, WAKE_UP_THS = 0x34, STATUS_DUP = 0x37, X_OFS_USR = 0x3c, CTRL7 = 0x3f };
enum { BOOT = 128, SOFT_RESET = 64, BDU = 8, IF_ADD_INC = 4, I2C_DISABLE = 2, SIM = 1 };
enum { PP_OD = 32, H_LACTIVE = 8, BY_REGISTER = 2, CONVERT = 1 };
enum { LOW_POWER, HIGH_PERFORMANCE, ON_DEMAND };

/* The datasheet gives no time for any of these: estimates that leave a program room. */
#define START_UP (20 * NH_MS)
#define RESET_TIME (5 * NH_US)
#define PULSE (75 * NH_US)

typedef struct lis2dw12 {
    serial line;
    uint8_t own[128];
    int16_t data[3], temperature;
    double hertz, band, density;
    bool ready, pulse;
    halves words;
    nh_time ready_at, pulse_ends, next;
    uint64_t dice;
} lis2dw12;

static int mode(const lis2dw12 *b) {
    return b->own[CTRL1] >> 2 & 3;
}

static void pins(nh_part *p, lis2dw12 *b) {
    const uint8_t *own = b->own;
    bool now = own[CTRL7] >> 7 ? b->pulse : b->ready, one = own[CTRL4] & 1 && now, two = own[CTRL5] & 1 && now;
    static const int LINE[2] = {PIN_INT1, PIN_INT2};
    if (own[CTRL7] & 64)
        one = one || two, two = false;
    for (int i = 0; i < 2; i++) {
        bool high = (i ? two : one) == !(own[CTRL3] & H_LACTIVE);
        nh_drive(p, LINE[i], !high ? NH_LOW : own[CTRL3] & PP_OD ? NH_Z : NH_HIGH);
    }
}

/* 14 bits at the upper end of a word, 12 in the first of the low-power modes. */
static void sample(nh_part *p, lis2dw12 *b) {
    int range = b->own[CTRL6] >> 4 & 3;
    bool coarse = mode(b) != HIGH_PERFORMANCE && !(b->own[CTRL1] & 3);
    double step = (coarse ? 0.976e-3 : 0.244e-3) * (1 << range);
    int unit = coarse ? 16 : 4, most = 32768 / unit;
    for (int i = 0; i < 3; i++) {
        double x = rint(motion_accel(p, &b->dice, i, 0.020, b->density, b->band) / step);
        b->data[i] = (int16_t)(fmax(-most, fmin(most - 1, x)) * unit);
    }
    b->temperature = (int16_t)(rint((nh_stimulus(p, STIM_TEMPERATURE) - 25) * 16) * 16);
    b->ready = b->pulse = true;
    b->pulse_ends = nh_now(p) + PULSE;
}

static void go_on(nh_part *p, lis2dw12 *b) {
    if (b->pulse_ends <= nh_now(p)) {
        b->pulse_ends = NH_NEVER;
        b->pulse = false;
    }
    if (b->next <= nh_now(p)) {
        sample(p, b);
        b->next = mode(b) == ON_DEMAND ? NH_NEVER : b->next + motion_period(b->hertz);
        b->own[CTRL3] &= (uint8_t)~CONVERT;
    }
    pins(p, b);
    nh_wake_at(p, sooner(b->pulse_ends, b->next));
}

static void settle(nh_part *p, lis2dw12 *b) {
    static const double FAST[10] = {0, 12.5, 12.5, 25, 50, 100, 200, 400, 800, 1600};
    static const double SLOW[10] = {0, 1.6, 12.5, 25, 50, 100, 200, 200, 200, 200};
    /* Tables 11 and 12: the low-power modes 1 to 4 and high performance. */
    static const double DENSITY[2][5] = {{550e-6, 300e-6, 210e-6, 160e-6, 110e-6},
                                         {450e-6, 240e-6, 180e-6, 130e-6, 90e-6}};
    /* The same tables in uA: 1.6, 12.5, 25, 50, 100 and 200 Hz. */
    static const double DRAWS[2][4][6] = {
        {{0.38, 1, 1.5, 3, 5, 10},
         {0.45, 1.6, 3, 5.5, 10.5, 20.5},
         {0.55, 2.5, 4.5, 9, 17.5, 34.5},
         {0.65, 4, 8.5, 16, 32, 63}},
        {{0.4, 1.1, 2, 3.5, 6, 12}, {0.5, 2, 3.5, 7, 13, 25}, {0.6, 3, 6, 11, 21.5, 42}, {0.7, 5, 10, 20, 39, 77}}};
    static const int DIVIDER[4] = {2, 4, 10, 20};
    unsigned code = b->own[CTRL1] >> 4, power = b->own[CTRL1] & 3, filter = b->own[CTRL6] >> 6;
    bool quiet = b->own[CTRL6] & 4, high = mode(b) == HIGH_PERFORMANCE;
    double was = b->hertz;
    if (code > 9 || mode(b) == 3) {
        nh_fault(p, "0x%02x in CTRL1 is a rate or a mode that the datasheet does not have", b->own[CTRL1]);
        code = 0;
    }
    b->hertz = mode(b) == ON_DEMAND ? 0 : (high ? FAST : SLOW)[code];
    b->density = DENSITY[quiet][high ? 4 : power];
    /* Table 4: in the low-power modes the noise is that of 200 Hz at every rate. */
    b->band = high ? fmin(b->hertz / DIVIDER[filter], 400) : 200.0 / DIVIDER[filter];
    if (b->hertz != was)
        b->next = b->hertz > 0 ? nh_now(p) + motion_period(b->hertz) : NH_NEVER;
    double micro = b->hertz <= 0 ? 0.05 : high ? (quiet ? 120 : 90) : DRAWS[quiet][power][code < 6 ? code - 1 : 5];
    nh_load(p, PIN_VDD, micro * 1e-6);
}

static void reset(nh_part *p, lis2dw12 *b, nh_time takes) {
    serial line = b->line;
    uint64_t dice = b->dice;
    *b =
        (lis2dw12){.line = line, .dice = dice, .ready_at = nh_now(p) + takes, .pulse_ends = NH_NEVER, .next = NH_NEVER};
    b->own[WHO_AM_I] = 0x44;
    b->own[CTRL2] = IF_ADD_INC;
    settle(p, b);
}

/* ------------------------------------------------------------------ registers */

static uint8_t read_register(nh_part *p, void *state, int die, uint8_t reg) {
    lis2dw12 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at)
        return reg == CTRL2 ? IF_ADD_INC | SOFT_RESET : 0;
    if (reg == OUT_T_L)
        return (uint8_t)b->temperature;
    if (reg == OUT_T_H || reg == OUT_T)
        return (uint8_t)(b->temperature >> 8);
    if (reg == STATUS || reg == STATUS_DUP)
        return b->ready;
    if (reg >= OUT && reg < OUT_END) {
        int16_t x = b->data[(reg - OUT) / 2];
        return halves_read(&b->words, (reg - OUT) / 2, (uint8_t)(reg & 1 ? x >> 8 : x));
    }
    return b->own[reg];
}

static void taken(nh_part *p, void *state, int die, uint8_t reg) {
    lis2dw12 *b = state;
    if (reg < OUT || reg >= OUT_END || nh_now(p) < b->ready_at)
        return;
    halves_taken(&b->words, (reg - OUT) / 2, b->own[CTRL2] & BDU, read_register(p, b, die, reg ^ 1));
    if (reg & 1)
        b->ready = false;
    pins(p, b);
}

static void write_register(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte) {
    static const nh_time TURN_ON[4] = {1200 * NH_US, 1700 * NH_US, 2300 * NH_US, 3550 * NH_US}; /* 3.2.2 */
    lis2dw12 *b = state;
    (void)die;
    if (nh_now(p) < b->ready_at) {
        nh_fault(p, "the program writes register 0x%02x while the chip starts or resets", reg);
        return;
    }
    if (reg < CTRL1 || reg > CTRL7) {
        nh_fault(p, "register 0x%02x must not be written: that may ruin the chip", reg);
        return;
    }
    if ((reg >= OUT_T && reg < FIFO_CTRL) || (reg >= STATUS_DUP && reg < X_OFS_USR))
        return;
    if (reg == CTRL2 && byte & (SOFT_RESET | BOOT)) {
        reset(p, b, byte & BOOT ? START_UP : RESET_TIME);
        go_on(p, b);
        return;
    }
    if ((reg == CTRL2 && byte & (32 | SIM)) || (reg == CTRL3 && byte & 0xc0) || (reg == CTRL4 && byte & 0xfe) ||
        (reg == CTRL5 && byte & 0xfe) || (reg == CTRL6 && byte & 8) || (reg >= FIFO_CTRL && reg < CTRL7 && byte) ||
        (reg == CTRL7 && byte & 0x1f))
        nh_fault(p, "the program writes 0x%02x into register 0x%02x: this model lacks what that turns on", byte, reg);
    b->own[reg] = byte;
    if (mode(b) == ON_DEMAND && reg == CTRL3 && byte & CONVERT && byte & BY_REGISTER)
        b->next = nh_now(p) + TURN_ON[b->own[CTRL1] & 3];
    if (mode(b) == ON_DEMAND && reg == CTRL3 && !(byte & BY_REGISTER))
        nh_fault(p, "a conversion started at INT2 is not in this model");
    if (reg == CTRL1 || reg == CTRL6)
        settle(p, b);
    go_on(p, b);
}

static uint8_t next_register(void *state, int die, uint8_t reg) {
    (void)die;
    return ((lis2dw12 *)state)->own[CTRL2] & IF_ADD_INC ? (reg + 1) & 127 : reg;
}

static const registers REGISTERS = {read_register, taken, write_register, next_register};
static const wires WIRES = {0, PIN_SCL_SPC, PIN_SDA_SDI_SDO, PIN_SDO_SA0, 0, 100 * NH_NS};

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_pull(p, PIN_CS, NH_HIGH);
    nh_pull(p, PIN_SDO_SA0, NH_HIGH);
    reset(p, state, START_UP);
    go_on(p, state);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    lis2dw12 *b = state;
    if (pin == PIN_CS)
        serial_select(p, &b->line, &WIRES, high);
    if (pin == PIN_SCL_SPC)
        serial_clock(p, b, &b->line, &WIRES, &REGISTERS, high);
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    return serial_word(p, state, &((lis2dw12 *)state)->line, &WIRES, &REGISTERS, port, in, bits);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    lis2dw12 *b = state;
    (void)port;
    if (!nh_level(p, PIN_CS) || b->own[CTRL2] & I2C_DISABLE)
        return false;
    if (nh_level(p, PIN_SDO_SA0)) {
        nh_fault(p, "SA0 is high or open: it answers at 0x19 then, and this part is described with 0x18");
        return false;
    }
    serial_i2c_start(&b->line, read);
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    serial_i2c_write(p, state, &((lis2dw12 *)state)->line, 0, &REGISTERS, byte);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return serial_i2c_read(p, state, &((lis2dw12 *)state)->line, 0, &REGISTERS);
}

const nh_model lis2dw12_model = {
    .name = "lis2dw12",
    .state_size = sizeof(lis2dw12),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
