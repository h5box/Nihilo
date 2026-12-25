/* Bosch Sensortec BMP581, after the datasheet BST-BMP581-DS004-13.
 *
 * Where the sheet leaves a choice: STATUS keeps 0x02, for the ready core of bit 0 is not
 * in its reset value.
 *
 * Left out: SPI, I3C, noise, the FIFO and the memory a user may write. Who asks for one of
 * the last two is told. */
#include "nh_model.h"

#define REGMAP_NEXT 1
#include "model/regmap/regmap.h"

enum {
    INT_CONFIG = 0x14,
    INT_SOURCE = 0x15,
    FIFO_SEL = 0x18,
    DATA = 0x1d, /* temperature, then pressure, each with its low byte first */
    INT_STATUS = 0x27,
    DSP_CONFIG = 0x30,
    DSP_IIR = 0x31,
    THRESHOLD = 0x32,
    RANGE = 0x34,
    OOR_CONFIG = 0x35,
    OSR = 0x36,
    ODR = 0x37,
    OSR_EFF = 0x38,
    CMD = 0x7e,
};
enum { LATCHED = 1, ACTIVE_HIGH = 2, OPEN_DRAIN = 4, PIN_ENABLED = 8 }; /* of INT_CONFIG */
enum { READY = 0x01, BEYOND = 0x08 };                                   /* of INT_STATUS */
enum { PRESS_EN = 0x40 };                                               /* of OSR_CONFIG */
enum { DEEP_DISABLED = 0x80 };                                          /* of ODR_CONFIG */
enum { RESET_WORD = 0xb6, UNLOCK_WORD = 0x5d };
enum { STANDBY, NORMAL, FORCED, CONTINUOUS };

#define START_UP (2 * NH_MS)
#define TO_STANDBY (5 * NH_MS / 2)
#define PULSE (105 * NH_US)
#define DEEP_AMPS 0.55e-6
#define STANDBY_AMPS 1e-6
#define PEAK_AMPS 260e-6

typedef struct chip {
    regmap map;
    nh_time started;       /* end of the start-up */
    nh_time begins, done;  /* of a measurement */
    nh_time next;          /* grid of the output rate */
    nh_time stands;        /* standby is reached */
    nh_time pulse, silent; /* ends of a pulse of INT and of the gap after it */
    double filtered[2];    /* temperature and pressure, in counts */
    bool filled[2];
    uint8_t mode, later; /* what runs, and what comes after standby */
    uint8_t beyond;
    bool reading, holds; /* a burst is on the bus, a result waits for its end */
    uint8_t held[6];
} chip;

/* A knob, whatever somebody has set it to. */
static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}

/* ------------------------------------------------------------------- timing */

static double period_ms(unsigned odr) {
    static const double HERTZ[] = {240,  218.537, 199.111, 179.2, 160,    149.333, 140, 129.855, 120,  110.164, 100.299,
                                   89.6, 80,      70,      60,    50.056, 45.025,  40,  35,      30,   25.005,  20,
                                   15,   10,      5,       4,     3,      2,       1,   0.5,     0.25, 0.125};
    return 1000 / HERTZ[odr >> 2 & 31];
}

/* Table 4, of both conversions. */
static double conversion_ms(unsigned osr) {
    static const double PRESSURE[] = {1, 1.7, 2.9, 5.4, 10.4, 20.4, 40.4, 80.4};
    static const double TEMPERATURE[] = {1, 1.1, 1.5, 2.1, 3.3, 5.8, 10.8, 20.8};
    return TEMPERATURE[osr & 7] + (osr & PRESS_EN ? PRESSURE[osr >> 3 & 7] : 0);
}

static bool deep(nh_part *p, const chip *c) {
    unsigned odr = get(p, c, ODR);
    return !(odr & DEEP_DISABLED) && period_ms(odr) > 200 && !get(p, c, FIFO_SEL) && !get(p, c, DSP_IIR);
}

/* Table 7: the fastest rate by oversampling of pressure and of temperature. */
static bool fits(unsigned osr, unsigned odr) {
    static const uint8_t HERTZ[8][8] = {
        {240, 240, 240, 240, 200, 130, 80, 40}, {240, 240, 240, 220, 180, 120, 70, 40},
        {220, 220, 200, 180, 140, 100, 70, 40}, {140, 140, 130, 120, 100, 80, 50, 35},
        {80, 80, 80, 70, 70, 50, 45, 30},       {45, 45, 40, 40, 40, 35, 30, 20},
        {20, 20, 20, 20, 20, 20, 15, 15},       {10, 10, 10, 10, 10, 10, 10, 5},
    };
    /* The rates have broken parts, as 45.025 Hz. */
    return 1000 / period_ms(odr) < HERTZ[osr & PRESS_EN ? osr >> 3 & 7 : 0][osr & 7] + 0.5;
}

/* What it measures with: another setting than it was told if there is no time for that. */
static unsigned effective(nh_part *p, chip *c) {
    unsigned osr = get(p, c, OSR), odr = get(p, c, ODR);
    bool valid = fits(osr, odr);
    if (!valid && c->mode == NORMAL && osr & PRESS_EN)
        osr = PRESS_EN | (period_ms(odr) < 1000 / 159.0 ? 0 : 0x09);
    regmap_set(p, &c->map, OSR_EFF, (osr & 0x3f) | (valid ? 0x80 : 0));
    return osr;
}

static nh_time ms(double t) {
    return (nh_time)(t * NH_MS);
}

/* It measures so long after now, and in NORMAL mode in its grid from then on. */
static void begin(nh_part *p, chip *c, double after_ms) {
    c->begins = nh_now(p) + ms(after_ms);
    c->next = NH_NEVER;
}

static void enter(nh_part *p, chip *c, unsigned mode) {
    bool sleeps = deep(p, c);
    c->mode = (uint8_t)mode;
    c->begins = c->done = c->next = c->stands = NH_NEVER;
    regmap_set(p, &c->map, ODR, (get(p, c, ODR) & ~3u) | mode);
    if (mode == STANDBY)
        return;
    if (mode != FORCED)
        c->filled[0] = c->filled[1] = false;
    begin(p, c, sleeps ? 4 : 3);
}

/* -------------------------------------------------------------- the interrupt */

static bool raised(nh_part *p, const chip *c) {
    return get(p, c, INT_STATUS) & get(p, c, INT_SOURCE) & (READY | BEYOND);
}

static void update(nh_part *p, chip *c) {
    unsigned how = get(p, c, INT_CONFIG);
    bool asserted = how & LATCHED ? raised(p, c) : c->pulse != NH_NEVER;
    bool high = asserted == !!(how & ACTIVE_HIGH);
    nh_drive(p, PIN_INT, !(how & PIN_ENABLED) ? NH_Z : !high ? NH_LOW : how & OPEN_DRAIN ? NH_Z : NH_HIGH);
    nh_load(p, PIN_VDD, c->done != NH_NEVER ? PEAK_AMPS : deep(p, c) ? DEEP_AMPS : STANDBY_AMPS);
    nh_time first = c->started;
    nh_time times[] = {c->begins, c->done, c->next, c->stands, c->pulse, c->silent};
    for (int i = 0; i < 6; i++)
        first = times[i] < first ? times[i] : first;
    nh_wake_at(p, first);
}

/* Section 4.7.1: only sources enabled in INT_SOURCE appear in INT_STATUS (POR comes from reset). */
static void flag(nh_part *p, chip *c, unsigned bits) {
    unsigned enabled = bits & get(p, c, INT_SOURCE);
    if (!enabled)
        return;
    regmap_set(p, &c->map, INT_STATUS, get(p, c, INT_STATUS) | enabled);
    if (!(get(p, c, INT_CONFIG) & LATCHED) && c->pulse == NH_NEVER && c->silent == NH_NEVER)
        c->pulse = nh_now(p) + PULSE;
}

/* --------------------------------------------------------------- measurements */

static void show(nh_part *p, chip *c) {
    for (unsigned i = 0; i < sizeof c->held; i++)
        regmap_set(p, &c->map, DATA + i, c->held[i]);
    c->holds = false;
}

static double filter(nh_part *p, chip *c, int what, double counts) {
    int coefficient = (1 << (get(p, c, DSP_IIR) >> 3 * what & 7)) - 1;
    c->filtered[what] = c->filled[what] ? (c->filtered[what] * coefficient + counts) / (coefficient + 1) : counts;
    c->filled[what] = true;
    return c->filtered[what];
}

static void compare(nh_part *p, chip *c, double pascals) {
    static const uint8_t LIMIT[] = {1, 3, 7, 15};
    unsigned how = get(p, c, OOR_CONFIG);
    int middle = (int)(get(p, c, THRESHOLD) | get(p, c, THRESHOLD + 1) << 8 | (how & 1) << 16);
    int window = (int)get(p, c, RANGE);
    if (!(get(p, c, INT_SOURCE) & BEYOND) || (pascals <= middle + window && pascals >= middle - window)) {
        c->beyond = 0;
        return;
    }
    if (c->beyond < 255)
        c->beyond++;
    if (c->beyond >= LIMIT[how >> 6])
        flag(p, c, BEYOND);
}

static void finish(nh_part *p, chip *c) {
    unsigned dsp = get(p, c, DSP_CONFIG), osr = get(p, c, OSR);
    double off = knob(p, STIM_DEVIATION, -3, 3);
    double celsius = knob(p, STIM_TEMPERATURE, -60, 120);
    double pressure = knob(p, STIM_PRESSURE, 0, 1300e2);
    double error = celsius >= -5 && celsius <= 65 ? 30 : 75;
    double counts[2] = {(celsius + 0.5 * off) * 65536, (pressure + error * off) * 64};
    counts[1] = counts[1] > 0 ? counts[1] : 0;
    bool has[2] = {true, osr & PRESS_EN};

    if (c->mode == FORCED && dsp & 0x04)
        c->filled[0] = c->filled[1] = false;
    for (int i = 0; i < 2; i++) {
        double smooth = has[i] ? filter(p, c, i, counts[i]) : 0;
        int32_t v = has[i] ? (int32_t)(dsp >> (3 + 2 * i) & 1 ? smooth : counts[i]) : 0x7f7f7f;
        for (int k = 0; k < 3; k++)
            c->held[3 * i + k] = (uint8_t)((uint32_t)v >> 8 * k);
        if (i == 1 && has[1])
            compare(p, c, (dsp & 0x80 ? smooth : counts[1]) / 64);
    }
    c->holds = true;
    if (!c->reading)
        show(p, c);
    flag(p, c, READY);

    c->done = NH_NEVER;
    if (c->mode == FORCED)
        enter(p, c, STANDBY);
    if (c->mode == CONTINUOUS)
        c->begins = nh_now(p);
}

static void start(nh_part *p, chip *c) {
    regmap_reset(p, &c->map, c->map.pointer);
    c->started = nh_now(p) + START_UP;
    c->begins = c->done = c->next = c->stands = c->pulse = c->silent = NH_NEVER;
    c->mode = c->later = STANDBY;
    c->beyond = 0;
    c->holds = c->filled[0] = c->filled[1] = false;
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}
static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    (void)address, (void)value;
    ((chip *)state)->reading = true;
    update(p, state);
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == CMD && value == RESET_WORD)
        start(p, c);
    if (address == CMD && value == UNLOCK_WORD)
        nh_fault(p, "command 0x5d opens the memory for users, which this model does not have");
    if (address == FIFO_SEL && value & 3)
        nh_fault(p, "FIFO_SEL turns the FIFO on, which this model does not have");
    if (address == ODR) {
        unsigned asked = value & 3;
        /* A read returns the mode that it is in, not the one it was told. */
        regmap_set(p, &c->map, ODR, ((unsigned)value & ~3u) | c->mode);
        if (asked == STANDBY && c->mode != STANDBY) {
            if (c->stands == NH_NEVER)
                c->stands = nh_now(p) + TO_STANDBY;
        } else if (asked != STANDBY && c->mode == STANDBY) {
            enter(p, c, asked);
        } else if (asked != c->mode) {
            nh_note(p, "from one mode to another it goes by standby only: the mode stays");
        }
    }
    if ((address == ODR || address == OSR) && (c->mode == NORMAL || c->mode == CONTINUOUS)) {
        c->done = NH_NEVER;
        begin(p, c, deep(p, c) ? 4 : 3);
    }
    if (address == ODR || address == OSR)
        effective(p, c);
    update(p, c);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    if (nh_level(p, PIN_SDO))
        nh_fault(p, "SDO is high: it answers at 0x47 then, and this part is described with 0x46");
    if (!nh_level(p, PIN_CSB))
        nh_fault(p, "CSB is low while it starts: it speaks SPI from now on, and this part is described with I2C");
    start(p, c);
    update(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    if (c->started <= now)
        c->started = NH_NEVER;
    if (c->pulse <= now) {
        c->pulse = NH_NEVER;
        c->silent = now + PULSE;
    }
    if (c->silent <= now)
        c->silent = NH_NEVER;
    if (c->stands <= now)
        enter(p, c, STANDBY);
    if (c->done <= now)
        finish(p, c);
    if (c->next <= now) {
        c->next = NH_NEVER;
        c->begins = now;
    }
    if (c->begins <= now) {
        /* The clock of the sensor may be wrong by 10 %, a conversion by 5 %. */
        double slow = knob(p, STIM_SLOWNESS, -1, 1);
        c->begins = NH_NEVER;
        c->done = now + ms(conversion_ms(effective(p, c)) * (1 + 0.05 * slow));
        if (c->mode == NORMAL)
            c->next = now + ms(period_ms(get(p, c, ODR)) * (1 + 0.1 * slow));
    }
    update(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
    if (c->started != NH_NEVER)
        return false;
    c->reading = false;
    if (c->holds)
        show(p, c);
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
    chip *c = state;
    (void)port;
    regmap_stop(p, state, &c->map);
    c->reading = false;
    if (c->holds)
        show(p, c);
}

const nh_model bmp581 = {
    .name = "bmp581",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
