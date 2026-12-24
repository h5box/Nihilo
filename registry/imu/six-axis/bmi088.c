/* Bosch BMI088 after its datasheet BST-BMI088-DS000-19, revision 1.9 (January 2024): an
 * accelerometer and a gyroscope that share a clock, a data line and nothing else.
 *
 * Not in here: I2C, on which it has two addresses at once; both FIFOs, the self-tests, the lag of the filters, the
 * tolerance of the data rate, how offset and gain follow the temperature. */
#include "motion.h"
#include "serial.h"

enum { ACC, GYR };

/* Registers of the accelerometer. */
enum {
    A_ID = 0x00,
    A_ERROR = 0x02,
    A_STATUS = 0x03,
    A_DATA = 0x12,
    A_TIME = 0x18,
    A_INT_STATUS = 0x1d,
    A_TEMP = 0x22,
    A_LENGTH = 0x24,
    A_FIFO = 0x26,
    A_CONF = 0x40,
    A_RANGE = 0x41,
    A_FIFO_ON = 0x49,
    A_INT1 = 0x53,
    A_INT2 = 0x54,
    A_MAP = 0x58,
    A_SELF_TEST = 0x6d,
    A_SAVE = 0x7c,
    A_ON = 0x7d,
    A_RESET = 0x7e
};
/* And of the gyroscope. */
enum {
    G_ID = 0x00,
    G_DATA = 0x02,
    G_INT_STATUS = 0x0a,
    G_RANGE = 0x0f,
    G_BANDWIDTH = 0x10,
    G_POWER = 0x11,
    G_RESET = 0x14,
    G_INT_ON = 0x15,
    G_INT_PINS = 0x16,
    G_MAP = 0x18,
    G_SELF_TEST = 0x3c,
    G_FIFO_MODE = 0x3e,
    G_FIFO = 0x3f
};
enum { RESET_CODE = 0xb6, READY = 0x80, ACTIVE_HIGH = 2, IS_OUTPUT = 8 };

#define A_BOOT NH_MS /* 4.1.1 */
#define A_SETTLE (450 * NH_US)
#define G_BOOT (30 * NH_MS)
#define A_SLOW_WRITE (450 * NH_US) /* table 13, asleep */
#define FAST_WRITE (2 * NH_US)
#define G_PULSE (340 * NH_US) /* 280 to 400 us */
#define A_PULSE (100 * NH_US) /* an estimate: "cleared automatically" */
#define TICK_PS 39062500u     /* 5.3.5 */

typedef struct half {
    serial line;
    int16_t data[3];
    uint8_t locked[3]; /* the upper byte, since the lower one was read */
    uint8_t lock;      /* a bit for each axis */
    uint8_t own[128];
    nh_time ready_at, settled_at, sample_at, quiet_at, written_at;
    bool wrote;
} half;

typedef struct bmi088 {
    half die[2];
    uint64_t dice;
    bool acc_spi;
} bmi088;

static bool speaks_spi(nh_part *p) {
    return !nh_level(p, PIN_PS);
}

/* -------------------------------------------------------------------- samples */

static bool runs(const bmi088 *b, int die) {
    const uint8_t *own = b->die[die].own;
    return die == ACC ? own[A_ON] == 4 && own[A_SAVE] == 0 : own[G_POWER] == 0;
}

/* Data rate, and bandwidth in `band`. */
static double rate(const bmi088 *b, int die, double *band) {
    static const uint16_t A_BAND[3][8] = {
        {1, 3, 5, 10, 20, 40, 80, 145}, {2, 5, 9, 19, 38, 75, 140, 234}, {5, 10, 20, 40, 80, 145, 230, 280}};
    static const uint16_t G_RATE[8] = {2000, 2000, 1000, 400, 200, 100, 200, 100};
    static const uint16_t G_BAND[8] = {532, 230, 116, 47, 23, 12, 64, 32};
    const uint8_t *own = b->die[die].own;
    if (die == GYR) {
        *band = G_BAND[own[G_BANDWIDTH] & 7];
        return G_RATE[own[G_BANDWIDTH] & 7];
    }
    int odr = (own[A_CONF] & 15) - 5, filter = (own[A_CONF] >> 4) - 8;
    if (odr < 0 || odr > 7 || filter < 0 || filter > 2)
        return 0;
    *band = A_BAND[filter][odr];
    return 12.5 * (1 << odr);
}

static void interrupt(nh_part *p, bmi088 *b, int die, bool on) {
    const uint8_t *own = b->die[die].own;
    if (die == ACC) {
        static const int PINS[2] = {PIN_INT1, PIN_INT2};
        for (int i = 0; i < 2; i++) {
            uint8_t how = own[A_INT1 + i];
            bool active = on && own[A_MAP] >> (4 * i + 2) & 1, high = active == !!(how & ACTIVE_HIGH);
            bool open = how & 4;
            nh_drive(p, PINS[i], !(how & IS_OUTPUT) || (open && high) ? NH_Z : high ? NH_HIGH : NH_LOW);
        }
        return;
    }
    static const int PINS[2] = {PIN_INT3, PIN_INT4};
    for (int i = 0; i < 2; i++) {
        unsigned how = own[G_INT_PINS] >> 2 * i;
        bool active = on && own[G_INT_ON] >> 7 && own[G_MAP] >> 7 * i & 1, high = active == (how & 1);
        nh_drive(p, PINS[i], how & 2 && high ? NH_Z : high ? NH_HIGH : NH_LOW);
    }
}

static void sample(nh_part *p, bmi088 *b, int die) {
    half *h = &b->die[die];
    double band = 0, hertz = rate(b, die, &band);
    h->sample_at = nh_now(p) + motion_period(hertz);
    for (int axis = 0; axis < 3; axis++) {
        if (die == ACC) {
            double g = motion_accel(p, &b->dice, axis, 0.020, axis == 2 ? 190e-6 : 160e-6, band);
            h->data[axis] = motion_word(g * (10920 >> (h->own[A_RANGE] & 3)));
        } else {
            double dps = motion_gyro(p, &b->dice, axis, 1, 0.014, band);
            h->data[axis] = motion_word(dps * 16.384 * (1 << h->own[G_RANGE]));
        }
    }
    h->own[die == ACC ? A_STATUS : G_INT_STATUS] |= READY;
    if (die == ACC)
        h->own[A_INT_STATUS] |= READY;
    h->quiet_at = nh_now(p) + (die == ACC ? A_PULSE : G_PULSE);
    interrupt(p, b, die, true);
}

/* Settings have changed: the next sample is one period away. */
static void restart(nh_part *p, bmi088 *b, int die) {
    half *h = &b->die[die];
    double band, hertz = rate(b, die, &band);
    nh_time from = nh_now(p);
    from = from > h->ready_at ? from : h->ready_at;
    from = from > h->settled_at ? from : h->settled_at;
    h->sample_at = runs(b, die) && hertz > 0 ? from + motion_period(hertz) : NH_NEVER;
    interrupt(p, b, die, false);
    nh_load(p, PIN_VDD, (runs(b, ACC) ? 150e-6 : 3e-6) + (runs(b, GYR) ? 5e-3 : 25e-6));
}

static void go_on(nh_part *p, bmi088 *b) {
    nh_time next = NH_NEVER, now = nh_now(p);
    for (int die = 0; die < 2; die++) {
        half *h = &b->die[die];
        if (h->quiet_at <= now) {
            h->quiet_at = NH_NEVER;
            if (die == GYR)
                h->own[G_INT_STATUS] &= (uint8_t)~READY;
            interrupt(p, b, die, false);
        }
        if (h->sample_at <= now)
            sample(p, b, die);
        next = sooner(next, sooner(h->quiet_at, h->sample_at));
    }
    nh_wake_at(p, next);
}

static void reset(nh_part *p, bmi088 *b, int die) {
    half *h = &b->die[die];
    serial line = h->line;
    *h = (half){.line = line, .sample_at = NH_NEVER, .quiet_at = NH_NEVER};
    h->ready_at = nh_now(p) + (die == ACC ? A_BOOT : G_BOOT);
    if (die == ACC) {
        h->own[A_ID] = 0x1e;
        h->own[A_STATUS] = 0x10;
        h->own[A_CONF] = 0xa8;
        h->own[A_RANGE] = 1;
        h->own[A_LENGTH + 1] = 0x80;
        h->own[A_FIFO_ON] = 0x10;
        h->own[A_SAVE] = 3;
    } else {
        h->own[G_ID] = 0x0f;
        h->own[G_BANDWIDTH] = 0x80;
        h->own[G_INT_PINS] = 15;
    }
    restart(p, b, die);
}

/* ------------------------------------------------------------------ registers */

static uint8_t read_register(nh_part *p, void *state, int die, uint8_t reg) {
    bmi088 *b = state;
    half *h = &b->die[die];
    int data = reg - (die == ACC ? A_DATA : G_DATA);
    if (nh_now(p) < h->ready_at)
        return 0;
    if (reg == (die == ACC ? A_FIFO : G_FIFO))
        nh_fault(p, "the program reads the FIFO: this model has none");
    if (data >= 0 && data < 6) {
        int axis = data / 2;
        uint8_t upper = h->lock >> axis & 1 ? h->locked[axis] : (uint8_t)(h->data[axis] >> 8);
        return data & 1 ? upper : (uint8_t)h->data[axis];
    }
    if (die == ACC && reg >= A_TIME && reg < A_TIME + 3)
        return (uint8_t)(nh_now(p) / TICK_PS >> 8 * (reg - A_TIME));
    if (die == ACC && (reg == A_TEMP || reg == A_TEMP + 1)) {
        unsigned code = (unsigned)lrint((nh_stimulus(p, STIM_TEMPERATURE) - 23) / 0.125) & 0x7ff;
        return (uint8_t)(reg == A_TEMP ? code >> 3 : code << 5);
    }
    if (die == GYR && reg == G_SELF_TEST)
        return 0x10;
    return h->own[reg & 127];
}

static void taken(nh_part *p, void *state, int die, uint8_t reg) {
    half *h = &((bmi088 *)state)->die[die];
    int data = reg - (die == ACC ? A_DATA : G_DATA);
    (void)p;
    if (data >= 0 && data < 6) {
        int axis = data / 2;
        if (data & 1) {
            h->lock &= (uint8_t) ~(1 << axis);
        } else {
            h->locked[axis] = (uint8_t)(h->data[axis] >> 8);
            h->lock |= (uint8_t)(1 << axis);
        }
        if (die == ACC)
            h->own[A_STATUS] &= (uint8_t)~READY;
    }
    if (die == ACC && reg == A_INT_STATUS)
        h->own[A_INT_STATUS] = 0;
}

static bool is_free(int die, uint8_t reg) {
    if (die == ACC)
        return (reg >= A_CONF && reg <= A_MAP) || reg == A_SAVE || reg == A_ON;
    return (reg >= G_RANGE && reg <= G_POWER) || (reg >= G_INT_ON && reg <= 0x3d && reg != G_SELF_TEST);
}

static void write_register(nh_part *p, void *state, int die, uint8_t reg, uint8_t byte) {
    bmi088 *b = state;
    half *h = &b->die[die];
    nh_time now = nh_now(p), pause = die == ACC && h->own[A_SAVE] ? A_SLOW_WRITE : FAST_WRITE;
    if (now < h->ready_at) {
        nh_fault(p, "the program writes register 0x%02x of the %s, which is still waking up: it takes %d ms", reg,
                 die == ACC ? "accelerometer" : "gyroscope", die == ACC ? 1 : 30);
        return;
    }
    if (h->wrote && now - h->written_at < pause)
        nh_fault(p, "the program writes two registers of the %s within %.0f us: it takes %.0f us to take one in",
                 die == ACC ? "accelerometer" : "gyroscope", (double)(now - h->written_at) / NH_US,
                 (double)pause / NH_US);
    h->wrote = true;
    h->written_at = now;
    if (reg == (die == ACC ? A_RESET : G_RESET)) {
        if (byte == RESET_CODE)
            reset(p, b, die);
        go_on(p, b);
        return;
    }
    if (die == ACC ? reg == A_FIFO_ON && byte & 0x40 : reg == G_FIFO_MODE && byte)
        nh_fault(p, "the program turns the FIFO on: this model has none");
    if (reg == (die == ACC ? A_SELF_TEST : G_SELF_TEST) && byte)
        nh_fault(p, "the program starts a self-test: this model has none");
    if (!is_free(die, reg))
        return;
    if (die == GYR && reg == G_RANGE && byte > 4)
        nh_fault(p, "the program sets a range of the gyroscope that the datasheet does not know: %d", byte);
    h->own[reg] = die == GYR && reg == G_RANGE && byte > 4 ? 0 : byte;
    if (die == GYR && reg == G_BANDWIDTH)
        h->own[reg] |= 0x80;
    double band;
    if (die == ACC && reg == A_CONF) {
        bool wrong = rate(b, ACC, &band) == 0;
        h->own[A_ERROR] = wrong ? 1 << 2 : 0;
        if (wrong)
            nh_fault(p, "the program sets ACC_CONF to 0x%02x: the datasheet reserves that", byte);
    }
    if (die == ACC && reg == A_ON && byte == 4)
        h->settled_at = now + A_SETTLE;
    if (die == GYR && reg == G_POWER)
        h->ready_at = now + G_BOOT;
    if (die == ACC ? reg == A_CONF || reg == A_SAVE || reg == A_ON : reg == G_BANDWIDTH || reg == G_POWER)
        restart(p, b, die);
    else
        interrupt(p, b, die, false);
    go_on(p, b);
}

static uint8_t next_register(void *state, int die, uint8_t reg) {
    (void)state;
    return reg == (die == ACC ? A_FIFO : G_FIFO) ? reg : reg + 1;
}

static const registers REGISTERS = {read_register, taken, write_register, next_register};
static const wires WIRES[2] = {{ACC, PIN_SCL_SCK, PIN_SDA_SDI, PIN_SDO1, 1, 100 * NH_NS},
                               {GYR, PIN_SCL_SCK, PIN_SDA_SDI, PIN_SDO2, 0, 100 * NH_NS}};

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    bmi088 *b = state;
    if (!on)
        return;
    if (!speaks_spi(p))
        nh_fault(p, "PS is high and asks for I2C: this model speaks SPI alone");
    nh_pull(p, PIN_CSB1, NH_HIGH);
    nh_pull(p, PIN_CSB2, NH_HIGH);
    reset(p, b, ACC);
    reset(p, b, GYR);
    go_on(p, b);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    bmi088 *b = state;
    if (!speaks_spi(p))
        return;
    if (pin == PIN_CSB1) {
        /* 3: it starts with I2C and changes at this edge, for good. One that comes with
         * the supply is none. */
        b->acc_spi = b->acc_spi || (high && b->die[ACC].line.selected);
        if (b->acc_spi)
            serial_select(p, &b->die[ACC].line, &WIRES[ACC], high);
        b->die[ACC].line.selected = !high;
    }
    if (pin == PIN_CSB2)
        serial_select(p, &b->die[GYR].line, &WIRES[GYR], high);
    if (pin == PIN_SCL_SCK) {
        if (b->acc_spi)
            serial_clock(p, b, &b->die[ACC].line, &WIRES[ACC], &REGISTERS, high);
        serial_clock(p, b, &b->die[GYR].line, &WIRES[GYR], &REGISTERS, high);
    }
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    bmi088 *b = state;
    int die = port == PORT_GYRO_SPI ? GYR : ACC;
    if (!speaks_spi(p) || (die == ACC && !b->acc_spi))
        return 1;
    return serial_word(p, b, &b->die[die].line, &WIRES[die], &REGISTERS, port, in, bits);
}

const nh_model bmi088_model = {
    .name = "bmi088",
    .state_size = sizeof(bmi088),
    .power = power,
    .wake = wake,
    .edge = edge,
    .spi = spi,
};
