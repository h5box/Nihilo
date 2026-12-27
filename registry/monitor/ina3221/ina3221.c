/* TI INA3221, after the datasheet SBOS576B. The registers stand in registers.csv.
 *
 * A conversion is the mean of its duration; here it is that of four moments in it.
 * Left out: the time-out of the bus; noise. With flags that do not latch the pins follow the latest comparison, while
 * the flags stay until they are read. */
#include "nh_model.h"

#include "model/regmap/regmap.h"

enum {
    CONFIG = 0x00,
    RESULTS = 0x01,
    LIMITS = 0x07,
    SUM = 0x0d,
    SUM_LIMIT = 0x0e,
    MASK = 0x0f,
    UPPER = 0x10,
    LOWER = 0x11
};

/* Of the configuration register. */
enum { RESET = 0x8000, CHANNEL_1 = 0x4000, CONTINUOUS = 4, WITH_BUS = 2, WITH_SHUNT = 1 };
/* Of the mask/enable register. */
enum {
    SUM_1 = 0x4000,
    KEEP_WARNING = 0x0800,
    KEEP_CRITICAL = 0x0400,
    CRITICAL_1 = 0x0200,
    SUM_OVER = 0x0040,
    WARNING_1 = 0x0020,
    POWER_VALID = 0x0004,
    TIMING_GOOD = 0x0002,
    READY = 0x0001,
};

enum { CHANNELS = 3, MOMENTS = 4 };
#define SHUNT_STEP 40e-6
#define BUS_STEP 8e-3
#define SHUNT_OFFSET 80e-6
#define BUS_OFFSET 16e-3
#define GAIN_ERROR 2.5e-3
#define RUN_AMPS 350e-6
#define DOWN_AMPS 0.5e-6
#define SEQUENCE_STEPS 150 /* 1.2 V */
#define SEQUENCE_ROUNDS 4  /* that channel 2 has after channel 1 */

typedef enum { FIRST_RAIL, SECOND_RAIL, SEQUENCE_OVER } sequence;

typedef struct chip {
    regmap map;
    nh_time next;              /* moment at which it looks, or NH_NEVER */
    double sum;                /* of the moments of this conversion */
    double mean[2 * CHANNELS]; /* what the results are rounded from */
    int32_t single[CHANNELS];  /* the last conversion of each shunt */
    uint8_t moments;           /* of this conversion so far */
    uint8_t channel;           /* what is converted now */
    bool bus;
    uint8_t critical, warning; /* a bit for each channel, and one for the sum */
    uint8_t sequence, rounds;
} chip;

static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}
static int32_t get_signed(nh_part *p, const chip *c, unsigned address) {
    return (int16_t)get(p, c, address);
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

/* Table 5, and the longest times of section 7.5. */
static nh_time moment(nh_part *p, const chip *c) {
    static const double TYPICAL[] = {140, 204, 332, 588, 1100, 2116, 4156, 8244};
    static const double LONGEST[] = {154, 224, 365, 646, 1210, 2328, 4572, 9068};
    unsigned code = get(p, c, CONFIG) >> (c->bus ? 6 : 3) & 7;
    double us = TYPICAL[code] + knob(p, STIM_SLOWNESS, 0, 1) * (LONGEST[code] - TYPICAL[code]);
    return (nh_time)(us / MOMENTS * NH_US);
}

static void show(nh_part *p, chip *c) {
    unsigned mask = get(p, c, MASK);
    bool critical = c->critical, warning = c->warning;
    if (mask & KEEP_CRITICAL)
        critical = mask & (CRITICAL_1 | CRITICAL_1 >> 1 | CRITICAL_1 >> 2 | SUM_OVER);
    if (mask & KEEP_WARNING)
        warning = mask & (WARNING_1 | WARNING_1 >> 1 | WARNING_1 >> 2);
    nh_drive(p, PIN_CRITICAL, critical ? NH_LOW : NH_Z);
    nh_drive(p, PIN_WARNING, warning ? NH_LOW : NH_Z);
    nh_drive(p, PIN_PV, mask & POWER_VALID ? NH_Z : NH_LOW);
    nh_drive(p, PIN_TC, mask & TIMING_GOOD ? NH_Z : NH_LOW);
    nh_load(p, PIN_VS, c->next != NH_NEVER ? RUN_AMPS : DOWN_AMPS);
    nh_tune(p, ELEM_LEAK_1_CLOSED, c->next != NH_NEVER);
    nh_tune(p, ELEM_LEAK_2_CLOSED, c->next != NH_NEVER);
    nh_tune(p, ELEM_LEAK_3_CLOSED, c->next != NH_NEVER);
    nh_wake_at(p, c->next);
}

/* The next enabled channel from `channel` on, CHANNELS if there is none. */
static unsigned enabled(unsigned config, unsigned channel) {
    while (channel < CHANNELS && !(config & CHANNEL_1 >> channel))
        channel++;
    return channel;
}

static void begin_conversion(nh_part *p, chip *c, unsigned channel, bool bus) {
    c->channel = (uint8_t)channel;
    c->bus = bus;
    c->moments = 0;
    c->sum = 0;
    c->next = nh_now(p) + moment(p, c);
}

static void begin(nh_part *p, chip *c) {
    unsigned config = get(p, c, CONFIG), first = enabled(config, 0);
    c->next = NH_NEVER;
    if (config & (WITH_BUS | WITH_SHUNT) && first < CHANNELS)
        begin_conversion(p, c, first, !(config & WITH_SHUNT));
}

/* After figure 23: the result goes the n-th part of the way to the new sample. How the chip rounds is not said; here
 * it keeps what is below a step. */
static int32_t averaged(nh_part *p, chip *c, int32_t sample) {
    static const uint16_t AVERAGES[] = {1, 4, 16, 64, 128, 256, 512, 1024};
    unsigned at = 2u * c->channel + c->bus;
    c->mean[at] += (sample - c->mean[at]) / AVERAGES[get(p, c, CONFIG) >> 9 & 7];
    int32_t result = between(c->mean[at], -0x1000, 0xfff);
    regmap_set(p, &c->map, RESULTS + at, (uint16_t)(result * 8));
    return result;
}

static void flag(nh_part *p, chip *c, uint8_t *pin, unsigned bit, unsigned mask_bit, bool beyond) {
    *pin = (uint8_t)(beyond ? *pin | 1u << bit : *pin & ~(1u << bit));
    if (beyond)
        change(p, c, MASK, mask_bit, true);
}

static void judge_sequence(chip *c, int32_t bus) {
    if (c->sequence == FIRST_RAIL && c->channel == 0 && bus >= SEQUENCE_STEPS) {
        c->sequence = SECOND_RAIL;
        c->rounds = 0;
    } else if (c->sequence == SECOND_RAIL && c->channel == 1) {
        if (bus >= SEQUENCE_STEPS)
            c->sequence = SEQUENCE_OVER;
        else
            c->rounds++;
    }
}

static const uint8_t PLUS[] = {PIN_IN1_P, PIN_IN2_P, PIN_IN3_P}, MINUS[] = {PIN_IN1_N, PIN_IN2_N, PIN_IN3_N};

static void finish_conversion(nh_part *p, chip *c) {
    double volts = c->sum / MOMENTS, off = knob(p, STIM_DEVIATION, -10, 10);
    volts *= 1 + off * GAIN_ERROR;
    if (c->bus) {
        int32_t bus = between((volts + off * BUS_OFFSET) / BUS_STEP, 0, 0xfff);
        bus = nh_converted_from(p, MINUS[c->channel], bus, 0, 0xfff);
        averaged(p, c, bus);
        judge_sequence(c, bus);
        if (c->sequence == SECOND_RAIL && c->rounds == SEQUENCE_ROUNDS && c->channel == 1) {
            change(p, c, MASK, TIMING_GOOD, false);
            c->sequence = SEQUENCE_OVER;
        }
        return;
    }
    int32_t shunt = between((volts + off * SHUNT_OFFSET) / SHUNT_STEP, -0x1000, 0xfff);
    shunt = nh_converted_from(p, PLUS[c->channel], shunt, -0x1000, 0xfff);
    unsigned limits = LIMITS + 2u * c->channel;
    c->single[c->channel] = shunt;
    int32_t mean = averaged(p, c, shunt);
    flag(p, c, &c->critical, c->channel, CRITICAL_1 >> c->channel, shunt > get_signed(p, c, limits) / 8);
    flag(p, c, &c->warning, c->channel, WARNING_1 >> c->channel, mean > get_signed(p, c, limits + 1) / 8);
}

/* All channels that are enabled have had their turn. */
static void finish_round(nh_part *p, chip *c) {
    unsigned config = get(p, c, CONFIG), mask = get(p, c, MASK);
    if (config & WITH_SHUNT && mask & (SUM_1 | SUM_1 >> 1 | SUM_1 >> 2)) {
        int32_t sum = 0;
        for (unsigned i = 0; i < CHANNELS; i++)
            sum += mask & SUM_1 >> i ? c->single[i] : 0;
        regmap_set(p, &c->map, SUM, (uint16_t)(sum * 2));
        flag(p, c, &c->critical, CHANNELS, SUM_OVER, sum > get_signed(p, c, SUM_LIMIT) / 2);
    }
    if (config & WITH_BUS) {
        /* The registers of channels that are off count as well: they keep what they last held. */
        int32_t limit = get_signed(p, c, mask & POWER_VALID ? LOWER : UPPER);
        bool valid = true;
        for (unsigned i = 0; i < CHANNELS; i++) {
            int32_t bus = get_signed(p, c, RESULTS + 2 * i + 1);
            valid = valid && (mask & POWER_VALID ? bus >= limit : bus > limit);
        }
        change(p, c, MASK, POWER_VALID, valid);
    }
    change(p, c, MASK, READY, true);
    if (config & CONTINUOUS)
        begin(p, c);
    else
        c->next = NH_NEVER;
}

static void look(nh_part *p, chip *c) {
    unsigned config = get(p, c, CONFIG);
    double minus = nh_volts(p, MINUS[c->channel]);
    c->sum += c->bus ? minus : nh_volts(p, PLUS[c->channel]) - minus;
    if (++c->moments < MOMENTS) {
        c->next = nh_now(p) + moment(p, c);
        return;
    }
    finish_conversion(p, c);
    if (!c->bus && config & WITH_BUS) {
        begin_conversion(p, c, c->channel, true);
        return;
    }
    unsigned next = enabled(config, c->channel + 1u);
    if (next < CHANNELS)
        begin_conversion(p, c, next, !(config & WITH_SHUNT));
    else
        finish_round(p, c);
}

/* As after power-up, but for the pin that says whether the rails are there. */
static void start(nh_part *p, chip *c, bool valid) {
    regmap_reset(p, &c->map, CONFIG);
    change(p, c, MASK, POWER_VALID, valid);
    for (unsigned i = 0; i < CHANNELS; i++)
        c->mean[2 * i] = c->mean[2 * i + 1] = c->single[i] = 0;
    c->critical = c->warning = 0;
    c->sequence = FIRST_RAIL;
    begin(p, c);
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}

static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    (void)address, (void)value;
    show(p, state);
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == CONFIG && value & RESET) {
        start(p, c, get(p, c, MASK) & POWER_VALID);
    } else if (address == CONFIG) {
        if (value & (WITH_BUS | WITH_SHUNT))
            change(p, c, MASK, READY, false);
        c->sequence = SEQUENCE_OVER;
        begin(p, c);
    }
    show(p, c);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    if (nh_level(p, PIN_A0))
        nh_fault(p, "A0 is high: it has another address then, and this part is described with 0x40");
    start(p, c, false);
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

const nh_model ina3221 = {
    .name = "ina3221",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
