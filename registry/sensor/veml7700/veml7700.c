/* Vishay VEML7700, after its datasheet 84286, revision 1.8, and the application note 84323
 * of 6 March 2025. Both correct what older revisions say: one count is 0.0042 lx, not 0.0036.
 *
 * The light is that of the white LED with which Vishay calibrates. What is not published:
 * how a measurement ends that is changed while it runs (here it starts anew), and when the
 * flags of register 6 go (here when they are read). The white channel, whose relation to
 * lux depends on the lamp, shows the same as the other one. */
#include "nh_model.h"

#define REGMAP_LITTLE 1
#include "model/regmap/regmap.h"

enum { CONFIG, HIGH_LIMIT, LOW_LIMIT, SAVING, ALS, WHITE, FLAGS };

/* Of the configuration, of power saving and of the flags. */
enum { INTERRUPTS = 0x0002, SHUTDOWN = 0x0001 };
enum { SAVES = 0x0001 };
enum { WAS_LOW = 0x8000, WAS_HIGH = 0x4000 };

#define WAKE_UP (2500 * NH_US)
#define FINEST 0.0042   /* lux for a count at gain 2 and 800 ms */
#define DARK_COUNTS 3.0 /* there, without light */
#define SHUTDOWN_AMPS 0.5e-6
#define ACTIVE_AMPS 45e-6

typedef struct chip {
    regmap map;
    nh_time done; /* end of the measurement that runs, or NH_NEVER */
    uint8_t beyond;
    bool above; /* which limit those were */
} chip;

/* A knob, whatever somebody has set it to. */
static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}

static double gain(unsigned config) {
    static const double GAIN[] = {1, 2, 0.125, 0.25};
    return GAIN[config >> 11 & 3];
}

/* Milliseconds, 0 for the settings that the table does not have. */
static double integration(unsigned config) {
    switch (config >> 6 & 15) {
    case 12:
        return 25;
    case 8:
        return 50;
    case 0:
        return 100;
    case 1:
        return 200;
    case 2:
        return 400;
    case 3:
        return 800;
    }
    return 0;
}

/* Table "Refresh time, IDD, and resolution relation", at 100 to 800 ms. */
static double saving_amps(unsigned mode, double ms) {
    static const double MICRO[4][4] = {{8, 13, 20, 28}, {5, 8, 13, 20}, {3, 5, 8, 13}, {2, 3, 5, 8}};
    return MICRO[mode][ms > 400 ? 3 : ms > 200 ? 2 : ms > 100 ? 1 : 0] * 1e-6;
}

static void update(nh_part *p, chip *c) {
    unsigned config = get(p, c, CONFIG), saving = get(p, c, SAVING);
    double amps = config & SHUTDOWN ? SHUTDOWN_AMPS
                  : saving & SAVES  ? saving_amps(saving >> 1 & 3, integration(config))
                                    : ACTIVE_AMPS;
    nh_load(p, PIN_VDD, amps);
    nh_wake_at(p, c->done);
}

/* The next measurement; in power saving there is a pause before all but the first. */
static void measure(nh_part *p, chip *c, bool first) {
    unsigned config = get(p, c, CONFIG), saving = get(p, c, SAVING);
    double ms = integration(config);
    c->done = NH_NEVER;
    if (config & SHUTDOWN)
        return;
    if (ms == 0) {
        nh_note(p, "there is no integration time with bits %u", config >> 6 & 15);
        return;
    }
    nh_time after = first ? WAKE_UP : saving & SAVES ? (500 * NH_MS) << (saving >> 1 & 3) : 0;
    /* The application note: "a tolerance of +/-30 % can be assumed". */
    ms *= 1 + 0.3 * knob(p, STIM_SLOWNESS, -1, 1);
    c->done = nh_now(p) + after + (nh_time)(ms * NH_MS);
}

/* The application note gives the light as a polynomial of what the counts say. This is
 * the other way round. */
static double seen(double lux) {
    double low = 0, high = 200e3;
    for (int i = 0; i < 60; i++) {
        double x = (low + high) / 2;
        double y = (((6.0135e-13 * x - 9.3924e-9) * x + 8.1488e-5) * x + 1.0023) * x;
        if (y < lux)
            low = x;
        else
            high = x;
    }
    return low;
}

static void judge(nh_part *p, chip *c, unsigned counts) {
    bool above = counts > get(p, c, HIGH_LIMIT), below = counts < get(p, c, LOW_LIMIT);
    unsigned config = get(p, c, CONFIG);
    if (!(config & INTERRUPTS) || (!above && !below)) {
        c->beyond = 0;
        return;
    }
    c->beyond = c->beyond && c->above == above ? c->beyond + 1 : 1;
    c->above = above;
    if (c->beyond < 1 << (config >> 4 & 3))
        return;
    c->beyond = 0;
    regmap_set(p, &c->map, FLAGS, get(p, c, FLAGS) | (above ? WAS_HIGH : WAS_LOW));
}

static void finish(nh_part *p, chip *c) {
    unsigned config = get(p, c, CONFIG);
    double share = gain(config) / 2 * integration(config) / 800;
    double lux = knob(p, STIM_LIGHT, 0, 1e6);
    /* "ALS output tolerance <= 10 %" */
    double counts = seen(lux) * (1 + 0.1 * knob(p, STIM_DEVIATION, -10, 10)) / FINEST * share + DARK_COUNTS * share;
    unsigned value = counts < 65535 ? (unsigned)(counts > 0 ? counts : 0) : 65535;
    regmap_set(p, &c->map, ALS, value);
    regmap_set(p, &c->map, WHITE, value);
    judge(p, c, value);
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}
static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    (void)p, (void)state, (void)address, (void)value;
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == CONFIG) {
        if (value & 0xe40c)
            nh_note(p, "bits 15 to 13, 10, 3 and 2 of the configuration have to be 0");
        measure(p, c, true);
    }
    update(p, c);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    regmap_reset(p, &c->map, CONFIG);
    c->beyond = 0;
    c->done = NH_NEVER;
    update(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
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

const nh_model veml7700 = {
    .name = "veml7700",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
