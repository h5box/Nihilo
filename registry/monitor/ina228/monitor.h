/* What the power monitors INA228 and INA237 of TI have in common, after the datasheets
 * SLYS021A and SBOSA20A. Which one it is, the file says that includes this:
 *
 *     FINE_BITS      0 or 4: how many bits its results have more than 16
 *     HAS_SUMS       whether it has ENERGY, CHARGE and SHUNT_TEMPCO
 *     POWER_SHIFT    POWER is CURRENT times VBUS over 2 to the power of this
 *     TEMP_BITS      of the 16 in DIETEMP
 *     SHUNT_OFFSET, BUS_OFFSET, GAIN_ERROR   the most the datasheet allows
 *
 * A conversion is the mean of its duration, but the temperature is that at its end.
 * Left out: the answer to the SMBus alert call, since the runtime calls a part by its own
 * address only; the high-speed mode; noise, which can be ten steps at 20 bits. Not
 * published, and assumed here: without ALATCH a read clears CNVRF, too. */
#ifndef MONITOR_H
#define MONITOR_H

#include "nh_model.h"

#include "model/regmap/regmap.h"

enum {
    CONFIG = 0x00,
    ADC_CONFIG = 0x01,
    SHUNT_CAL = 0x02,
    SHUNT_TEMPCO = 0x03,
    VSHUNT = 0x04,
    VBUS = 0x05,
    DIETEMP = 0x06,
    CURRENT = 0x07,
    POWER = 0x08,
    ENERGY = 0x09,
    CHARGE = 0x0a,
    DIAG = 0x0b,
    SOVL = 0x0c,
    SUVL = 0x0d,
    BOVL = 0x0e,
    BUVL = 0x0f,
    TEMP_LIMIT = 0x10,
    PWR_LIMIT = 0x11,
};
/* Of CONFIG. */
enum { RESET = 0x8000, RESET_SUMS = 0x4000, COMPENSATED = 0x20, FINE_RANGE = 0x10 };
/* Of ADC_CONFIG. What is converted, in this order. */
enum { CONTINUOUS = 0x8000 };
typedef enum { TEMPERATURE, SHUNT, BUS, KINDS } kind;
/* Of DIAG_ALRT. */
enum {
    LATCHED = 0x8000,
    ON_READY = 0x4000,
    OF_AVERAGE = 0x2000,
    ACTIVE_HIGH = 0x1000,
    ENERGY_FULL = 0x0800,
    CHARGE_FULL = 0x0400,
    OVERFLOW = 0x0200,
    HOT = 0x80,
    SHUNT_OVER = 0x40,
    SHUNT_UNDER = 0x20,
    BUS_OVER = 0x10,
    BUS_UNDER = 0x08,
    POWER_OVER = 0x04,
    READY = 0x02,
    ALARMS = 0xfc,
};

#define SHUNT_STEP (5e-6 / (1 << FINE_BITS))
#define BUS_STEP (3.125e-3 / (1 << FINE_BITS))
#define MOST ((INT32_C(0x8000) << FINE_BITS) - 1)
#define DEGREE_STEP (1 / 128.0)
#define TEMP_ERROR 1.0
#define CLOCK_ERROR 5e-3
#define SUM_LIMIT (INT64_C(1) << 40)
#define RUN_AMPS 640e-6
#define DOWN_AMPS 2.8e-6
#define START_TIME (300 * NH_US)
#define WAKE_TIME (60 * NH_US)

typedef struct chip {
    regmap map;
    nh_time next;    /* the end of this conversion, or of the delay before it, or NH_NEVER */
    nh_time from;    /* since when charge and energy are counted */
    nh_time began;   /* this conversion, or NH_NEVER during the delay, */
    double gathered; /* and what `gathered` was there */
    uint8_t now;
    uint16_t samples;
    int64_t sums[KINDS]; /* over the samples so far */
    int32_t last[KINDS]; /* the latest sample */
    int32_t current;
    double charge, energy;
} chip;

static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}
static void flag(nh_part *p, chip *c, unsigned bits, bool on) {
    unsigned v = get(p, c, DIAG);
    regmap_set(p, &c->map, DIAG, on ? v | bits : v & ~bits);
}

static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

static int32_t steps(double value, int32_t low, int32_t high) {
    double rounded = value + (value < 0 ? -0.5 : 0.5);
    return rounded < low ? low : rounded > high ? high : (int32_t)rounded;
}

static bool wanted(nh_part *p, const chip *c, unsigned what) {
    static const unsigned MODE[KINDS] = {0x4000, 0x2000, 0x1000};
    return get(p, c, ADC_CONFIG) & MODE[what];
}

static nh_time duration(nh_part *p, const chip *c) {
    static const uint16_t US[] = {50, 84, 150, 280, 540, 1052, 2074, 4120};
    static const uint8_t SHIFT[KINDS] = {3, 6, 9};
    double us = US[get(p, c, ADC_CONFIG) >> SHIFT[c->now] & 7];
    return (nh_time)(us / (1 + CLOCK_ERROR * knob(p, STIM_CLOCK, -1, 1)) * NH_US);
}

static void show(nh_part *p, chip *c) {
    unsigned diag = get(p, c, DIAG);
    bool alert = diag & ALARMS || (diag & ON_READY && diag & READY);
    nh_drive(p, PIN_ALERT, alert == !!(diag & ACTIVE_HIGH) ? NH_Z : NH_LOW);
    nh_load(p, PIN_VS, c->next != NH_NEVER ? RUN_AMPS : DOWN_AMPS);
    nh_wake_at(p, c->next);
}

/* The first kind from `what` on that is wanted, or KINDS. */
static unsigned following(nh_part *p, const chip *c, unsigned what) {
    while (what < KINDS && !wanted(p, c, what))
        what++;
    return what;
}

/* V s since the run began. */
static double gathered(nh_part *p, const chip *c) {
    if (c->now == TEMPERATURE)
        return 0;
    return c->now == SHUNT ? nh_volt_seconds(p, PIN_IN_P) - nh_volt_seconds(p, PIN_IN_N) : nh_volt_seconds(p, PIN_VBUS);
}

static void convert(nh_part *p, chip *c, unsigned what, nh_time delay) {
    c->now = (uint8_t)what;
    c->began = delay > 0 ? NH_NEVER : nh_now(p);
    c->gathered = gathered(p, c);
    c->next = nh_now(p) + (delay > 0 ? delay : duration(p, c));
}

static void begin(nh_part *p, chip *c, nh_time delay) {
    unsigned first = following(p, c, 0);
    c->samples = 0;
    for (int i = 0; i < KINDS; i++)
        c->sums[i] = 0;
    c->next = NH_NEVER;
    if (first < KINDS)
        convert(p, c, first, delay);
}

/* After power-up, or after firmware has said what to do. */
static void start(nh_part *p, chip *c, nh_time delay) {
    delay += (get(p, c, CONFIG) >> 6 & 255) * (2 * NH_MS);
    c->from = nh_now(p) + delay;
    begin(p, c, delay);
}

static void judge(nh_part *p, chip *c, unsigned alarm, bool beyond) {
    if (beyond || !(get(p, c, DIAG) & LATCHED))
        flag(p, c, alarm, beyond);
}

static void judge_kind(nh_part *p, chip *c, unsigned what, int32_t value) {
    if (what == TEMPERATURE)
        judge(p, c, HOT, value > (int16_t)get(p, c, TEMP_LIMIT));
    if (what == SHUNT) {
        judge(p, c, SHUNT_OVER, value > (int16_t)get(p, c, SOVL) * (1 << FINE_BITS));
        judge(p, c, SHUNT_UNDER, value < (int16_t)get(p, c, SUVL) * (1 << FINE_BITS));
    }
    if (what == BUS) {
        judge(p, c, BUS_OVER, value > (int32_t)get(p, c, BOVL) << FINE_BITS);
        judge(p, c, BUS_UNDER, value < (int32_t)get(p, c, BUVL) << FINE_BITS);
    }
}

static int32_t current_of(nh_part *p, chip *c, int32_t shunt) {
    unsigned cal = get(p, c, SHUNT_CAL);
    double current = cal ? shunt * 4096.0 / cal : 0;
#if HAS_SUMS
    if (get(p, c, CONFIG) & COMPENSATED)
        current /= 1 + (c->last[TEMPERATURE] * DEGREE_STEP - 25) * get(p, c, SHUNT_TEMPCO) * 1e-6;
#endif
    int32_t limited = steps(current, -MOST - 1, MOST);
    if (current > MOST + 0.5 || current < -MOST - 1.5)
        flag(p, c, OVERFLOW, true);
    return limited;
}

static uint32_t power_of(int32_t current, int32_t bus) {
    int64_t product = (int64_t)current * bus >> POWER_SHIFT;
    return (uint32_t)(product < 0 ? -product : product);
}

static void judge_power(nh_part *p, chip *c, uint32_t power) {
    judge(p, c, POWER_OVER, power > get(p, c, PWR_LIMIT) << 8);
}

/* CHARGE and ENERGY count what each round of conversions stands for, whatever the
 * averages do. In seconds of its own clock. */
static void count(nh_part *p, chip *c) {
#if HAS_SUMS
    double seconds = (double)(nh_now(p) - c->from) * 1e-12 * (1 + CLOCK_ERROR * knob(p, STIM_CLOCK, -1, 1));
    c->from = nh_now(p);
    c->charge += c->current * seconds;
    c->energy += power_of(c->current, c->last[BUS]) * seconds / 16;
    if (c->charge >= SUM_LIMIT / 2 || c->charge < -SUM_LIMIT / 2) {
        c->charge = 0;
        flag(p, c, CHARGE_FULL, true);
    }
    if (c->energy >= SUM_LIMIT) {
        c->energy = 0;
        flag(p, c, ENERGY_FULL, true);
    }
    regmap_set(p, &c->map, CHARGE, (uint64_t)(int64_t)c->charge & (SUM_LIMIT - 1));
    regmap_set(p, &c->map, ENERGY, (uint64_t)c->energy);
#else
    (void)p, (void)c;
#endif
}

static void finish_conversion(nh_part *p, chip *c) {
    double value = c->now == TEMPERATURE
                       ? knob(p, STIM_TEMPERATURE, -100, 200)
                       : (gathered(p, c) - c->gathered) * (double)NH_S / (double)(nh_now(p) - c->began),
           off = knob(p, STIM_DEVIATION, -10, 10);
    bool fine = get(p, c, CONFIG) & FINE_RANGE;
    int32_t result;
    if (c->now == TEMPERATURE) {
        int coarse = 1 << (16 - TEMP_BITS);
        result = steps((value + off * TEMP_ERROR) / DEGREE_STEP / coarse, -0x8000 / coarse, 0x7fff / coarse) * coarse;
    } else if (c->now == SHUNT) {
        value = value * (1 + off * GAIN_ERROR) + off * SHUNT_OFFSET;
        result = steps(value / (fine ? SHUNT_STEP / 4 : SHUNT_STEP), -MOST - 1, MOST);
        result = nh_converted_from(p, PIN_IN_P, result, -MOST - 1, MOST);
        flag(p, c, OVERFLOW, false);
        c->current = current_of(p, c, result);
    } else {
        result = steps((value * (1 + off * GAIN_ERROR) + off * BUS_OFFSET) / BUS_STEP, 0, MOST);
        result = nh_converted_from(p, PIN_VBUS, result, 0, MOST);
    }
    c->last[c->now] = result;
    c->sums[c->now] += result;
    if (!(get(p, c, DIAG) & OF_AVERAGE)) {
        judge_kind(p, c, c->now, result);
        if (c->now == BUS)
            judge_power(p, c, power_of(c->current, result));
    }
}

static void finish_all(nh_part *p, chip *c) {
    static const uint8_t REGISTER[KINDS] = {DIETEMP, VSHUNT, VBUS};
    unsigned bits = 16 + FINE_BITS;
    bool of_average = get(p, c, DIAG) & OF_AVERAGE;
    int32_t mean[KINDS];
    for (unsigned i = 0; i < KINDS; i++) {
        mean[i] = (int32_t)(c->sums[i] / c->samples);
        if (!wanted(p, c, i))
            continue;
        unsigned shift = i == TEMPERATURE ? 0 : FINE_BITS, width = i == TEMPERATURE ? 16 : bits;
        regmap_set(p, &c->map, REGISTER[i], ((uint32_t)mean[i] & ((1u << width) - 1)) << shift);
        if (of_average)
            judge_kind(p, c, i, mean[i]);
    }
    int32_t current = wanted(p, c, SHUNT) ? current_of(p, c, mean[SHUNT]) : c->current;
    regmap_set(p, &c->map, CURRENT, ((uint32_t)current & ((1u << bits) - 1)) << FINE_BITS);
    if (wanted(p, c, BUS)) {
        uint32_t power = power_of(current, mean[BUS]);
        regmap_set(p, &c->map, POWER, power);
        if (of_average)
            judge_power(p, c, power);
    }
    flag(p, c, READY, true);
    if (get(p, c, ADC_CONFIG) & CONTINUOUS)
        begin(p, c, 0);
    else
        c->next = NH_NEVER;
}

static void look(nh_part *p, chip *c) {
    static const uint16_t AVERAGES[] = {1, 4, 16, 64, 128, 256, 512, 1024};
    if (c->began == NH_NEVER) {
        convert(p, c, c->now, 0);
        return;
    }
    finish_conversion(p, c);
    unsigned next = following(p, c, c->now + 1u);
    if (next < KINDS) {
        convert(p, c, next, 0);
        return;
    }
    count(p, c);
    if (++c->samples < AVERAGES[get(p, c, ADC_CONFIG) & 7])
        convert(p, c, following(p, c, 0), 0);
    else
        finish_all(p, c);
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}

static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    if (address == DIAG && value & LATCHED)
        flag(p, state, ALARMS, false);
    if (address == CHARGE)
        flag(p, state, CHARGE_FULL, false);
    if (address == ENERGY)
        flag(p, state, ENERGY_FULL, false);
    show(p, state);
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == CONFIG && value & (RESET | RESET_SUMS)) {
        c->charge = c->energy = 0;
        flag(p, c, OVERFLOW, false);
#if HAS_SUMS
        regmap_set(p, &c->map, CHARGE, 0);
        regmap_set(p, &c->map, ENERGY, 0);
#endif
    }
    if (address == CONFIG && value & RESET) {
        regmap_reset(p, &c->map, CONFIG);
        start(p, c, START_TIME);
    } else if (address == ADC_CONFIG) {
        flag(p, c, READY, false);
        start(p, c, c->next == NH_NEVER ? WAKE_TIME : 0);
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
    start(p, c, START_TIME);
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

#define MONITOR(what)                                                                                                  \
    const nh_model what = {                                                                                            \
        .name = #what,                                                                                                 \
        .state_size = sizeof(chip),                                                                                    \
        .power = power,                                                                                                \
        .wake = wake,                                                                                                  \
        .i2c_start = i2c_start,                                                                                        \
        .i2c_write = i2c_write,                                                                                        \
        .i2c_read = i2c_read,                                                                                          \
        .i2c_stop = i2c_stop,                                                                                          \
    }

#endif
