/* TI INA226, after the datasheet SBOS547A. The registers stand in registers.csv.
 *
 * A conversion is the mean of its duration.
 * Left out: the answer to the SMBus alert call, since the runtime calls a part by its own
 * address only; the high-speed mode; noise, which is below one step. */
#include "nh_model.h"

#include "model/regmap/regmap.h"

enum { CONFIG = 0, SHUNT = 1, BUS = 2, POWER = 3, CURRENT = 4, CALIBRATION = 5, MASK = 6, LIMIT = 7 };

/* Of the configuration register. */
enum { RESET = 0x8000, MODE = 7, CONTINUOUS = 4, WITH_BUS = 2, WITH_SHUNT = 1 };
/* Of the mask/enable register. */
enum {
    SHUNT_OVER = 0x8000,
    SHUNT_UNDER = 0x4000,
    BUS_OVER = 0x2000,
    BUS_UNDER = 0x1000,
    POWER_OVER = 0x0800,
    ON_READY = 0x0400,
    ALERTED = 0x0010,
    READY = 0x0008,
    OVERFLOW = 0x0004,
    ACTIVE_HIGH = 0x0002,
    LATCHED = 0x0001,
};

#define SHUNT_STEP 2.5e-6
#define BUS_STEP 1.25e-3
#define SHUNT_OFFSET 10e-6
#define BUS_OFFSET 7.5e-3
#define GAIN_ERROR 1e-3
#define RUN_AMPS 330e-6
#define DOWN_AMPS 0.5e-6

typedef struct chip {
    regmap map;
    nh_time next, began; /* of this conversion the end, or NH_NEVER, and the beginning, */
    double from;         /* and what `gathered` was there */
    bool bus;            /* what is converted now */
    uint16_t samples;
    int64_t shunts, buses, currents, powers; /* sums over the samples so far */
    int32_t current;                         /* of this sample */
} chip;

static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}
static void change(nh_part *p, chip *c, unsigned address, unsigned bits, bool on) {
    unsigned v = get(p, c, address);
    regmap_set(p, &c->map, address, on ? v | bits : v & ~bits);
}

static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

static int32_t between(double steps, int32_t low, int32_t high) {
    double rounded = steps + (steps < 0 ? -0.5 : 0.5);
    return rounded < low ? low : rounded > high ? high : (int32_t)rounded;
}

/* Tables 7 and 8, and the longest times of section 6.5. */
static nh_time duration(nh_part *p, const chip *c) {
    static const double TYPICAL[] = {140, 204, 332, 588, 1100, 2116, 4156, 8244};
    static const double LONGEST[] = {154, 224, 365, 646, 1210, 2328, 4572, 9068};
    unsigned code = get(p, c, CONFIG) >> (c->bus ? 6 : 3) & 7;
    double us = TYPICAL[code] + knob(p, STIM_SLOWNESS, 0, 1) * (LONGEST[code] - TYPICAL[code]);
    return (nh_time)(us * NH_US);
}

static void show(nh_part *p, chip *c) {
    unsigned mask = get(p, c, MASK);
    bool alert = mask & ALERTED || (mask & ON_READY && mask & READY);
    nh_drive(p, PIN_ALERT, alert == !!(mask & ACTIVE_HIGH) ? NH_Z : NH_LOW);
    nh_load(p, PIN_VS, c->next != NH_NEVER ? RUN_AMPS : DOWN_AMPS);
    nh_wake_at(p, c->next);
}

/* V s since the run began. */
static double gathered(nh_part *p, const chip *c) {
    return c->bus ? nh_volt_seconds(p, PIN_VBUS) : nh_volt_seconds(p, PIN_IN_P) - nh_volt_seconds(p, PIN_IN_N);
}

static void begin_conversion(nh_part *p, chip *c, bool bus) {
    c->bus = bus;
    c->from = gathered(p, c);
    c->began = nh_now(p);
    c->next = c->began + duration(p, c);
}

static void begin(nh_part *p, chip *c) {
    unsigned mode = get(p, c, CONFIG) & MODE;
    c->samples = 0;
    c->shunts = c->buses = c->currents = c->powers = 0;
    c->next = NH_NEVER;
    if (mode & (WITH_BUS | WITH_SHUNT))
        begin_conversion(p, c, !(mode & WITH_SHUNT));
}

/* The highest of the bits that choose a function has the say. */
static void judge(nh_part *p, chip *c, unsigned kinds, int32_t value) {
    unsigned mask = get(p, c, MASK), chosen = 0;
    for (unsigned bit = SHUNT_OVER; bit >= POWER_OVER && !chosen; bit >>= 1)
        chosen = mask & bit;
    if (!(chosen & kinds))
        return;
    unsigned raw = get(p, c, LIMIT);
    int32_t limit = chosen == POWER_OVER ? (int32_t)raw : (int16_t)raw;
    bool beyond = chosen & (SHUNT_UNDER | BUS_UNDER) ? value < limit : value > limit;
    if (beyond || !(mask & LATCHED))
        change(p, c, MASK, ALERTED, beyond);
}

static int32_t scaled(nh_part *p, chip *c, int64_t value, int32_t low, int32_t high) {
    bool fits = value >= low && value <= high;
    if (!fits)
        change(p, c, MASK, OVERFLOW, true);
    return fits ? (int32_t)value : value < low ? low : high;
}

static void finish_conversion(nh_part *p, chip *c) {
    double volts = (gathered(p, c) - c->from) * (double)NH_S / (double)(nh_now(p) - c->began),
           off = knob(p, STIM_DEVIATION, -10, 10);
    if (c->bus) {
        int32_t bus = between((volts * (1 + off * GAIN_ERROR) + off * BUS_OFFSET) / BUS_STEP, 0, 0x7fff);
        bus = nh_converted_from(p, PIN_VBUS, bus, 0, 0x7fff);
        c->buses += bus;
        int64_t product = (int64_t)c->current * bus / 20000;
        int32_t power = scaled(p, c, product < 0 ? -product : product, 0, 0xffff);
        c->powers += power;
        judge(p, c, BUS_OVER | BUS_UNDER, bus);
        judge(p, c, POWER_OVER, power);
    } else {
        int32_t shunt = between((volts * (1 + off * GAIN_ERROR) + off * SHUNT_OFFSET) / SHUNT_STEP, -0x8000, 0x7fff);
        shunt = nh_converted_from(p, PIN_IN_P, shunt, -0x8000, 0x7fff);
        c->shunts += shunt;
        c->current = scaled(p, c, (int64_t)shunt * get(p, c, CALIBRATION) / 2048, -0x8000, 0x7fff);
        c->currents += c->current;
        judge(p, c, SHUNT_OVER | SHUNT_UNDER, shunt);
    }
}

static void finish_all(nh_part *p, chip *c, unsigned mode) {
    int64_t n = c->samples;
    if (mode & WITH_SHUNT) {
        regmap_set(p, &c->map, SHUNT, (uint16_t)(c->shunts / n));
        regmap_set(p, &c->map, CURRENT, (uint16_t)(c->currents / n));
    }
    if (mode & WITH_BUS) {
        regmap_set(p, &c->map, BUS, (uint16_t)(c->buses / n));
        regmap_set(p, &c->map, POWER, (uint16_t)(c->powers / n));
    }
    change(p, c, MASK, READY, true);
    if (mode & CONTINUOUS)
        begin(p, c);
    else
        c->next = NH_NEVER;
}

static void look(nh_part *p, chip *c) {
    static const uint16_t AVERAGES[] = {1, 4, 16, 64, 128, 256, 512, 1024};
    unsigned config = get(p, c, CONFIG), mode = config & MODE;
    if (c->samples == 0 && c->bus == !(mode & WITH_SHUNT))
        change(p, c, MASK, OVERFLOW, false);
    finish_conversion(p, c);
    if (!c->bus && mode & WITH_BUS) {
        begin_conversion(p, c, true);
        return;
    }
    if (++c->samples < AVERAGES[config >> 9 & 7])
        begin_conversion(p, c, !(mode & WITH_SHUNT));
    else
        finish_all(p, c, mode);
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}

static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == MASK && value & LATCHED)
        change(p, c, MASK, ALERTED, false);
    show(p, c);
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == CONFIG) {
        if (value & RESET)
            regmap_reset(p, &c->map, CONFIG);
        if (value & (WITH_BUS | WITH_SHUNT))
            change(p, c, MASK, READY, false);
        change(p, c, MASK, ALERTED, false);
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

const nh_model ina226 = {
    .name = "ina226",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
