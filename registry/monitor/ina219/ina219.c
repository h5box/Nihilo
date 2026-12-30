/* TI INA219, after the datasheet SBOS448G. The registers stand in registers.csv.
 *
 * A result is the mean of its duration.
 * Fewer than 12 bits make steps of 2, 4 or 8 of the last digit. Left out: that these are
 * wider in the larger ranges, which the maker does not say; the high-speed mode; the 40 us
 * it needs to wake up; noise. */
#include "nh_model.h"

#include "model/regmap/regmap.h"

enum { CONFIG = 0, SHUNT = 1, BUS = 2, POWER = 3, CURRENT = 4, CALIBRATION = 5 };
/* Of the configuration register. */
enum { RESET = 0x8000, UP_TO_32V = 0x2000, MODE = 7, CONTINUOUS = 4, WITH_BUS = 2, WITH_SHUNT = 1 };
/* Of the bus voltage register. */
enum { READY = 2, OVERFLOW = 1, FLAGS = 3 };

#define SHUNT_STEP 10e-6
#define BUS_STEP 4e-3
#define GAIN_ERROR 5e-3
#define RUN_AMPS 0.7e-3
#define DOWN_AMPS 6e-6

typedef struct chip {
    regmap map;
    nh_time next, began; /* of this result the end, or NH_NEVER, and the beginning, */
    double from;         /* and what `gathered` was there */
    bool bus;            /* what is converted now */
} chip;

static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}
static void flag(nh_part *p, chip *c, unsigned bits, bool on) {
    unsigned v = get(p, c, BUS);
    regmap_set(p, &c->map, BUS, on ? v | bits : v & ~bits);
}

static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

/* Table 5: the resolution, or 12 bits and how many samples. */
static unsigned setting(nh_part *p, const chip *c) {
    return get(p, c, CONFIG) >> (c->bus ? 7 : 3) & 15;
}
static unsigned samples(unsigned setting) {
    return setting & 8 ? 1u << (setting & 7) : 1;
}
static int coarseness(unsigned setting) {
    return setting & 8 ? 1 : 8 >> (setting & 3);
}
static nh_time duration(nh_part *p, unsigned setting) {
    static const double TYPICAL[] = {84, 148, 276, 532}, LONGEST[] = {93, 163, 304, 586};
    unsigned bits = setting & 8 ? 3 : setting & 3;
    double us = TYPICAL[bits] + knob(p, STIM_SLOWNESS, 0, 1) * (LONGEST[bits] - TYPICAL[bits]);
    return (nh_time)(us * samples(setting) * NH_US);
}

/* V s since the run began. */
static double gathered(nh_part *p, const chip *c) {
    return c->bus ? nh_volt_seconds(p, PIN_IN_N) : nh_volt_seconds(p, PIN_IN_P) - nh_volt_seconds(p, PIN_IN_N);
}

static void begin_conversion(nh_part *p, chip *c, bool bus) {
    c->bus = bus;
    c->from = gathered(p, c);
    c->began = nh_now(p);
    c->next = c->began + duration(p, setting(p, c));
}

static void begin(nh_part *p, chip *c) {
    unsigned mode = get(p, c, CONFIG) & MODE;
    c->next = NH_NEVER;
    if (mode & (WITH_BUS | WITH_SHUNT))
        begin_conversion(p, c, !(mode & WITH_SHUNT));
}

static void show(nh_part *p, chip *c) {
    bool down = (get(p, c, CONFIG) & MODE) == 0;
    nh_load(p, PIN_VS, down ? DOWN_AMPS : RUN_AMPS);
    nh_tune(p, ELEM_BIAS_P_AMPS, down ? 0 : 20e-6);
    nh_tune(p, ELEM_BIAS_N_AMPS, down ? 0 : 20e-6);
    nh_wake_at(p, c->next);
}

static int32_t steps(double value, int coarse, int32_t low, int32_t high) {
    double rounded = value / coarse + (value < 0 ? -0.5 : 0.5);
    int32_t whole = rounded < low ? low : rounded > high ? high : (int32_t)rounded;
    whole *= coarse;
    return whole < low ? low : whole > high ? high : whole;
}

static int32_t scaled(nh_part *p, chip *c, int64_t value, int32_t low, int32_t high) {
    if (value >= low && value <= high)
        return (int32_t)value;
    flag(p, c, OVERFLOW, true);
    return value < low ? low : high;
}

static void finish_conversion(nh_part *p, chip *c) {
    static const double OFFSET[] = {100e-6, 125e-6, 150e-6, 200e-6};
    unsigned config = get(p, c, CONFIG), range = config >> 11 & 3;
    double volts = (gathered(p, c) - c->from) * (double)NH_S / (double)(nh_now(p) - c->began),
           off = knob(p, STIM_DEVIATION, -10, 10);
    volts *= 1 + off * GAIN_ERROR;
    int coarse = coarseness(setting(p, c));
    if (c->bus) {
        int32_t bus = steps(volts / BUS_STEP, coarse, 0, config & UP_TO_32V ? 8000 : 4000);
        bus = nh_converted_from(p, PIN_IN_N, bus, 0, config & UP_TO_32V ? 8000 : 4000);
        regmap_set(p, &c->map, BUS, (uint16_t)(bus << 3) | (get(p, c, BUS) & FLAGS));
        int64_t product = (int64_t)(int16_t)get(p, c, CURRENT) * bus / 5000;
        regmap_set(p, &c->map, POWER, (uint64_t)scaled(p, c, product < 0 ? -product : product, 0, 0xffff));
    } else {
        int32_t most = 4000 << range;
        int32_t shunt = steps((volts + off * OFFSET[range]) / SHUNT_STEP, coarse, -most, most);
        shunt = nh_converted_from(p, PIN_IN_P, shunt, -most, most);
        regmap_set(p, &c->map, SHUNT, (uint16_t)shunt);
        flag(p, c, OVERFLOW, false);
        int64_t current = (int64_t)shunt * get(p, c, CALIBRATION) / 4096;
        regmap_set(p, &c->map, CURRENT, (uint16_t)scaled(p, c, current, -0x8000, 0x7fff));
    }
}

static void look(nh_part *p, chip *c) {
    unsigned mode = get(p, c, CONFIG) & MODE;
    finish_conversion(p, c);
    if (!c->bus && mode & WITH_BUS) {
        begin_conversion(p, c, true);
        return;
    }
    flag(p, c, READY, true);
    if (mode & CONTINUOUS)
        begin(p, c);
    else
        c->next = NH_NEVER;
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}

static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    (void)value;
    if (address == POWER)
        flag(p, state, READY, false);
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == CONFIG) {
        if (value & RESET)
            regmap_reset(p, &c->map, CONFIG);
        if (value & (WITH_BUS | WITH_SHUNT))
            flag(p, c, READY, false);
        begin(p, c);
    }
    show(p, c);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    if (nh_level(p, PIN_A0) || nh_level(p, PIN_A1))
        nh_fault(p, "A0 or A1 is high: it has another address then, and this part is described with 0x40");
    regmap_reset(p, &c->map, CONFIG);
    begin(p, c);
    show(p, c);
}

static void wake(nh_part *p, void *state) {
    look(p, state);
    show(p, state);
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

const nh_model ina219 = {
    .name = "ina219",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
