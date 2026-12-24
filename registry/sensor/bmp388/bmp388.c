/* Bosch Sensortec BMP388, after the datasheet BST-BMP388-DS001-07.
 *
 * The trimming of every piece is its own, and the datasheet prints no example: the numbers in
 * registers.csv are made up, so that the counts lie where the 24 bits have room for the whole
 * range. The model looks for the count at which the formulas of appendix 9 give what the air is
 * like.
 *
 * Left out: SPI, noise, the FIFO, the clock of the sensor in registers 0x0c to 0x0e, whose rate
 * the datasheet does not give, and the watchdog of I2C. Who asks for the FIFO is told. */
#include "nh_model.h"

#define REGMAP_NEXT 1
#define REGMAP_PAIRS 1
#include "model/regmap/regmap.h"

enum {
    ERR_REG = 0x02,
    STATUS = 0x03,
    DATA = 0x04, /* pressure, then temperature, each with its low byte first */
    DATA_END = 0x0a,
    INT_STATUS = 0x11,
    FIFO_CONFIG_1 = 0x17,
    INT_CTRL = 0x19,
    PWR_CTRL = 0x1b,
    OSR = 0x1c,
    ODR = 0x1d,
    CONFIG = 0x1f,
    CMD = 0x7e,
};
enum { CONF_ERR = 4, PRESS_READY = 0x20, TEMP_READY = 0x40, DATA_READY = 8 };
enum { OPEN_DRAIN = 1, ACTIVE_HIGH = 2, LATCHED = 4, READY_ENABLED = 0x40 }; /* of INT_CTRL */
enum { PRESSURE, TEMPERATURE };
enum { SLEEP = 0, FORCED = 1, NORMAL = 3 };

#define START_UP (2 * NH_MS)
#define SHOWN (2500 * NH_US)
#define SLEEP_AMPS 2e-6
/* The largest current while it measures the pressure; that of the temperature is 400 uA. */
#define MEASURING_AMPS 800e-6

typedef struct chip {
    regmap map;
    nh_time started, done, next, shown; /* or NH_NEVER; `shown`: until INT falls by itself */
    double filtered[2];                 /* in counts */
    bool filled[2];
    uint8_t mode, later;
    bool asked;          /* `later` waits for the end of the measurement */
    bool raised;         /* INT */
    bool reading, holds; /* a burst is on the bus, a result waits for its end */
    uint8_t held[DATA_END - DATA], fresh;
} chip;

/* A knob, whatever somebody has set it to. */
static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}
static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}

/* ---------------------------------------------------------- appendix 9, forwards */

static double byte(nh_part *p, const chip *c, unsigned address) {
    return (int8_t)get(p, c, address);
}
static double plain(nh_part *p, const chip *c, unsigned address) {
    return get(p, c, address) | get(p, c, address + 1) << 8;
}
static double word(nh_part *p, const chip *c, unsigned address) {
    return (int16_t)(get(p, c, address) | get(p, c, address + 1) << 8);
}

static double celsius_of(nh_part *p, const chip *c, double counts) {
    double d = counts - plain(p, c, 0x31) * 0x1p8;
    return d * plain(p, c, 0x33) * 0x1p-30 + d * d * byte(p, c, 0x35) * 0x1p-48;
}
static double pascals_of(nh_part *p, const chip *c, double counts, double t) {
    double offset = plain(p, c, 0x3c) * 0x1p3 + plain(p, c, 0x3e) * 0x1p-6 * t + byte(p, c, 0x40) * 0x1p-8 * t * t +
                    byte(p, c, 0x41) * 0x1p-15 * t * t * t;
    double slope = (word(p, c, 0x36) - 16384) * 0x1p-20 + (word(p, c, 0x38) - 16384) * 0x1p-29 * t +
                   byte(p, c, 0x3a) * 0x1p-32 * t * t + byte(p, c, 0x3b) * 0x1p-37 * t * t * t;
    double bend = (word(p, c, 0x42) + byte(p, c, 0x44) * t) * 0x1p-48;
    return offset + counts * (slope + counts * (bend + counts * byte(p, c, 0x45) * 0x1p-65));
}

static double counts_for(nh_part *p, const chip *c, int what, double value, double t) {
    double low = 0, high = 0xffffff;
    for (int i = 0; i < 40; i++) {
        double middle = (low + high) / 2;
        /* pressure falls while its counts grow */
        bool more = what == TEMPERATURE ? celsius_of(p, c, middle) < value : pascals_of(p, c, middle, t) > value;
        if (more)
            low = middle;
        else
            high = middle;
    }
    return low;
}

/* ------------------------------------------------------------------------ time */

static int doublings(unsigned bits) {
    return bits < 5 ? (int)bits : 5;
}
/* The equation of page 27, and what table 22 has at most, to 0.2 % for all six. */
static nh_time conversion(nh_part *p, const chip *c) {
    unsigned power = get(p, c, PWR_CTRL), osr = get(p, c, OSR);
    double ms = 0.234, slow = knob(p, STIM_SLOWNESS, 0, 1);
    if (power & 1)
        ms += 0.392 + 2 * (1 << doublings(osr & 7));
    if (power & 2)
        ms += 0.313 + 2 * (1 << doublings(osr >> 3 & 7));
    return (nh_time)((ms + (0.133 * ms + 0.1) * slow) * NH_MS);
}
static nh_time period(nh_part *p, const chip *c) {
    unsigned odr = get(p, c, ODR);
    return (5 * NH_MS) << (odr < 17 ? odr : 17);
}

/* ------------------------------------------------------------------- interrupt */

static void update(nh_part *p, chip *c) {
    unsigned how = get(p, c, INT_CTRL);
    bool high = c->raised == !!(how & ACTIVE_HIGH);
    nh_drive(p, PIN_INT, !high ? NH_LOW : how & OPEN_DRAIN ? NH_Z : NH_HIGH);
    nh_load(p, PIN_VDD, c->done != NH_NEVER ? MEASURING_AMPS : SLEEP_AMPS);
    nh_time first = c->started, times[] = {c->done, c->next, c->shown};
    for (int i = 0; i < 3; i++)
        first = times[i] < first ? times[i] : first;
    nh_wake_at(p, first);
}

static void show(nh_part *p, chip *c) {
    for (unsigned i = 0; i < sizeof c->held; i++)
        regmap_set(p, &c->map, DATA + i, c->held[i]);
    regmap_set(p, &c->map, STATUS, get(p, c, STATUS) | c->fresh);
    c->holds = false;
}

/* ----------------------------------------------------------------- measurements */

static void measure(nh_part *p, chip *c) {
    nh_time takes = conversion(p, c);
    c->done = nh_now(p) + takes;
    c->next = NH_NEVER;
    if (c->mode == NORMAL)
        c->next = nh_now(p) + period(p, c);
}

static void set_mode(nh_part *p, chip *c, unsigned mode) {
    mode = mode == 2 ? FORCED : mode;
    c->asked = false;
    /* From forced to normal and back it goes by sleep only. */
    if (mode != SLEEP && c->mode != SLEEP) {
        if (mode != c->mode)
            nh_note(p, "from one mode to another it goes by sleep only: the mode stays");
        mode = c->mode;
    } else {
        c->mode = (uint8_t)mode;
        c->next = NH_NEVER;
        if (mode == NORMAL && conversion(p, c) > period(p, c)) {
            /* What it does then the datasheet does not say. */
            regmap_set(p, &c->map, ERR_REG, get(p, c, ERR_REG) | CONF_ERR);
            nh_note(p, "ODR is faster than it can measure with this OSR: it does not start");
            c->mode = SLEEP;
        } else if (mode != SLEEP) {
            measure(p, c);
        }
    }
    regmap_set(p, &c->map, PWR_CTRL, (get(p, c, PWR_CTRL) & 3) | (unsigned)c->mode << 4);
}

static unsigned smooth(nh_part *p, chip *c, int what, double counts) {
    int coefficient = (1 << (get(p, c, CONFIG) >> 1 & 7)) - 1;
    c->filtered[what] = c->filled[what] ? (c->filtered[what] * coefficient + counts) / (coefficient + 1) : counts;
    c->filled[what] = true;
    return (unsigned)(c->filtered[what] + 0.5);
}

static void finish(nh_part *p, chip *c) {
    unsigned power = get(p, c, PWR_CTRL);
    double off = knob(p, STIM_DEVIATION, -3, 3);
    double celsius = knob(p, STIM_TEMPERATURE, -60, 120);
    /* Page 7 and 8, typical: the sheet has no largest ones for either. */
    double t = counts_for(p, c, TEMPERATURE, celsius + 0.3 * off, 0);
    /* Bosch trims both together: a wrong temperature does not make the pressure wrong. */
    double t_seen = celsius_of(p, c, (unsigned)(t + 0.5));
    double up = counts_for(p, c, PRESSURE, knob(p, STIM_PRESSURE, 0, 1400e2) + 50 * off, t_seen);
    unsigned out[2] = {0x800000, 0x800000};
    if (power & 1)
        out[PRESSURE] = smooth(p, c, PRESSURE, up);
    if (power & 2)
        out[TEMPERATURE] = smooth(p, c, TEMPERATURE, t);
    for (int i = 0; i < 6; i++)
        c->held[i] = (uint8_t)(out[i / 3] >> 8 * (i % 3));
    c->fresh = (power & 1 ? PRESS_READY : 0) | (power & 2 ? TEMP_READY : 0);
    c->holds = true;
    if (!c->reading)
        show(p, c);
    if (get(p, c, INT_CTRL) & READY_ENABLED) {
        regmap_set(p, &c->map, INT_STATUS, get(p, c, INT_STATUS) | DATA_READY);
        c->raised = true;
        c->shown = get(p, c, INT_CTRL) & LATCHED ? NH_NEVER : nh_now(p) + SHOWN;
    }

    c->done = NH_NEVER;
    if (c->mode == FORCED) {
        c->mode = SLEEP;
        regmap_set(p, &c->map, PWR_CTRL, power & 3);
    }
    if (c->asked)
        set_mode(p, c, c->later);
}

static void start(nh_part *p, chip *c) {
    regmap_reset(p, &c->map, c->map.pointer);
    c->started = nh_now(p) + START_UP;
    c->done = c->next = c->shown = NH_NEVER;
    c->mode = SLEEP;
    c->asked = c->holds = c->raised = c->filled[0] = c->filled[1] = false;
}

/* ------------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}
static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    (void)value;
    if (address >= DATA && address < DATA_END) {
        c->reading = true;
        regmap_set(p, &c->map, STATUS, get(p, c, STATUS) & ~(address < DATA + 3 ? PRESS_READY : TEMP_READY));
    }
    if (address == INT_STATUS && c->raised) {
        c->raised = false;
        c->shown = NH_NEVER;
        update(p, c);
    }
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == CMD && value == 0xb6)
        start(p, c);
    if (address == FIFO_CONFIG_1 && value & 1)
        nh_fault(p, "FIFO_CONFIG_1 turns the FIFO on, which this model does not have");
    if (address == CONFIG)
        c->filled[0] = c->filled[1] = false;
    if (address == PWR_CTRL) {
        unsigned mode = (unsigned)value >> 4 & 3;
        /* A read returns the mode that it is in. */
        regmap_set(p, &c->map, PWR_CTRL, ((unsigned)value & 3) | (unsigned)c->mode << 4);
        if (c->done == NH_NEVER) {
            set_mode(p, c, mode);
        } else if (!c->asked) {
            c->later = (uint8_t)mode;
            c->asked = true;
        }
    }
    update(p, c);
}

/* ------------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    if (nh_level(p, PIN_SDO))
        nh_fault(p, "SDO is high: it answers at 0x77 then, and this part is described with 0x76");
    if (!nh_level(p, PIN_CSB))
        nh_fault(p, "CSB is low while it starts: it speaks SPI from now on, and this part is described with I2C");
    start(p, c);
    update(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->started <= nh_now(p))
        c->started = NH_NEVER;
    if (c->shown <= nh_now(p)) {
        c->shown = NH_NEVER;
        c->raised = false;
    }
    if (c->done <= nh_now(p))
        finish(p, c);
    if (c->next <= nh_now(p))
        measure(p, c);
    update(p, c);
}

/* A burst has ended: what was measured meanwhile appears. */
static void end_burst(nh_part *p, chip *c) {
    c->reading = false;
    if (c->holds)
        show(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
    if (c->started != NH_NEVER) /* the time to first communication */
        return false;
    end_burst(p, c);
    return regmap_start(p, state, &c->map, read);
}
static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    return regmap_write(p, state, &((chip *)state)->map, byte);
}
static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return regmap_next(p, state, &((chip *)state)->map);
}
static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    regmap_stop(p, state, &((chip *)state)->map);
    end_burst(p, state);
}

const nh_model bmp388 = {
    .name = "bmp388",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
