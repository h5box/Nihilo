/* Lite-On LTR-303ALS-01, after its datasheet BNS-OD-FC002/A4, and the LTR-329ALS-01, which has
 * the same registers without those of the interrupt, and no pin for it.
 *
 * The light is that of the white LED of 10000 K with which Lite-On measures: between its two
 * diodes lies the ratio that the sheet gives for it. What is not published: what the chip does
 * while it starts (here it ignores what is written), and when the interrupt goes (here
 * when a measurement lies within the limits again). The interrupt compares channel 0. */
#include "nh_model.h"

#define REGMAP_NEXT 1
#include "model/regmap/regmap.h"

enum {
    CONTROL = 0x80,
    RATE = 0x85,
    DATA = 0x88, /* channel 1, then channel 0, each with its low byte first */
    LAST_DATA = 0x8b,
    STATUS = 0x8c,
    INTERRUPT = 0x8f,
    HIGH_LIMIT = 0x97,
    LOW_LIMIT = 0x99,
    PERSIST = 0x9e,
};
enum { ACTIVE = 0x01, RESET = 0x02 };                /* of CONTROL */
enum { INVALID = 0x80, ALARM = 0x08, FRESH = 0x04 }; /* of STATUS */
enum { ACTIVE_HIGH = 0x04, ENABLED = 0x02 };         /* of INTERRUPT */

#define WAKE_UP (10 * NH_MS)
/* Typical counts for a lux at gain 1 and 100 ms: 4675 and 1500 are the middle of what the
 * sheet allows at 200 lx, gain 96 and 50 ms. */
#define COUNTS_0 (4675 / 200.0 / 96 * 2)
#define COUNTS_1 (1500 / 200.0 / 96 * 2)
#define ACTIVE_AMPS 220e-6
#define STANDBY_AMPS 5e-6

typedef struct chip {
    regmap map;
    nh_time started, done; /* end of the start-up and of the measurement, or NH_NEVER */
    uint16_t held[2];      /* a result that waits until the last one has been read */
    uint8_t held_gain;
    bool reading, holds;
    uint8_t ignored; /* register that was written too early and not again, or 0 */
    uint8_t beyond;
} chip;

/* A knob, whatever somebody has set it to. */
static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}
#ifdef PIN_INT
static unsigned get_pair(nh_part *p, const chip *c, unsigned address) {
    return get(p, c, address) | get(p, c, address + 1) << 8;
}
#endif

static double gain(unsigned bits) {
    static const double GAIN[] = {1, 2, 4, 8, 0, 0, 48, 96};
    return GAIN[bits & 7];
}

static void update(nh_part *p, chip *c) {
#ifdef PIN_INT
    unsigned interrupt = get(p, c, INTERRUPT);
    bool alarm = interrupt & ENABLED && get(p, c, STATUS) & ALARM;
    bool high = alarm == !!(interrupt & ACTIVE_HIGH);
    nh_drive(p, PIN_INT, !(interrupt & ENABLED) || high ? NH_Z : NH_LOW);
#endif
    nh_load(p, PIN_VDD, get(p, c, CONTROL) & ACTIVE ? ACTIVE_AMPS : STANDBY_AMPS);
    nh_wake_at(p, c->started < c->done ? c->started : c->done);
}

static double repeat(unsigned rate) {
    static const double MS[] = {50, 100, 200, 500, 1000, 2000, 2000, 2000};
    return MS[rate & 7];
}
/* It is not longer than the time until the next one. */
static double integration(unsigned rate) {
    static const double MS[] = {100, 50, 200, 400, 150, 250, 300, 350};
    double ms = MS[rate >> 3 & 7];
    return ms < repeat(rate) ? ms : repeat(rate);
}

static void measure(nh_part *p, chip *c, bool first) {
    unsigned rate = get(p, c, RATE);
    nh_time first_after = WAKE_UP + (nh_time)(integration(rate) * NH_MS);
    c->done = nh_now(p) + (first ? first_after : (nh_time)(repeat(rate) * NH_MS));
}

static void show(nh_part *p, chip *c, const uint16_t *counts, unsigned gain_bits) {
    for (unsigned i = 0; i < 4; i++)
        regmap_set(p, &c->map, DATA + i, counts[i / 2] >> 8 * (i % 2) & 0xff);
    unsigned alarm = get(p, c, STATUS) & ALARM;
    regmap_set(p, &c->map, STATUS, FRESH | gain_bits << 4 | alarm | (gain(gain_bits) == 0 ? INVALID : 0));
}

static uint16_t convert(nh_part *p, double lux, double per_lux, double tolerance, double scale, double dark) {
    double deviation = knob(p, STIM_DEVIATION, -3, 3);
    double counts = lux * per_lux * (1 + tolerance * deviation) * scale + dark * (1 + deviation);
    return counts < 65535 ? (uint16_t)(counts > 0 ? counts : 0) : 65535;
}

static void finish(nh_part *p, chip *c) {
    unsigned bits = get(p, c, CONTROL) >> 2 & 7;
    double lux = knob(p, STIM_LIGHT, 0, 1e6), scale = gain(bits) * integration(get(p, c, RATE)) / 100;
    /* 0 to 6 counts without light, at the largest gain and 50 ms */
    double dark = 3 * scale / 48;
    uint16_t counts[2] = {
        convert(p, lux, COUNTS_1, 0.3, scale, dark),
        convert(p, lux, COUNTS_0, 0.305, scale, dark),
    };

#ifdef PIN_INT
    bool beyond = counts[1] > get_pair(p, c, HIGH_LIMIT) || counts[1] < get_pair(p, c, LOW_LIMIT);
    c->beyond = beyond ? (c->beyond < 255 ? c->beyond + 1 : 255) : 0;
    unsigned status = get(p, c, STATUS) & ~(unsigned)ALARM;
    regmap_set(p, &c->map, STATUS, status | (c->beyond > get(p, c, PERSIST) ? ALARM : 0));
#endif

    if (c->reading) {
        c->held[0] = counts[0];
        c->held[1] = counts[1];
        c->held_gain = (uint8_t)bits;
        c->holds = true;
    } else {
        show(p, c, counts, bits);
    }
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}

/* The four bytes stay together from the first to the last that is read. */
static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    (void)value;
    if (address >= DATA && c->ignored) {
        nh_note(p, "register 0x%02x was written in the first %.0f ms, which it ignores, and not again", c->ignored,
                nh_param(p, PARAM_START_UP) * 1000);
        c->ignored = 0;
    }
    if (address >= DATA && address < LAST_DATA)
        c->reading = true;
    if (address == LAST_DATA) {
        c->reading = false;
        regmap_set(p, &c->map, STATUS, get(p, c, STATUS) & ~(unsigned)FRESH);
        if (c->holds)
            show(p, c, c->held, c->held_gain);
        c->holds = false;
    }
    update(p, c);
}

static void reset(nh_part *p, chip *c) {
    regmap_reset(p, &c->map, c->map.pointer);
    c->started = nh_now(p) + (nh_time)(nh_param(p, PARAM_START_UP) * (double)NH_S);
    c->done = NH_NEVER;
    c->reading = c->holds = false;
    c->beyond = 0;
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (c->started != NH_NEVER) {
        c->ignored = (uint8_t)address;
        c->map.value[regmap_own(p, address)] = REGMAP[regmap_own(p, address)].reset;
        return;
    }
    if (address == c->ignored)
        c->ignored = 0;
    if (address == CONTROL) {
        if (value & RESET)
            reset(p, c);
        else if (!(value & ACTIVE))
            c->done = NH_NEVER;
        else if (c->done == NH_NEVER)
            measure(p, c, true);
        if (gain((unsigned)value >> 2) == 0)
            nh_note(p, "gain %u is reserved", (unsigned)value >> 2 & 7);
    }
    if (address == INTERRUPT && c->done != NH_NEVER)
        nh_note(p, "the interrupt is set up while it measures, and should be before");
    update(p, c);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    reset(p, state);
    update(p, state);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->started <= nh_now(p))
        c->started = NH_NEVER;
    if (c->done <= nh_now(p)) {
        finish(p, c);
        measure(p, c, false);
    }
    update(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    (void)port;
    return regmap_start(p, state, &((chip *)state)->map, read);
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
}

const nh_model ltr303 = {
    .name = "ltr303",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
