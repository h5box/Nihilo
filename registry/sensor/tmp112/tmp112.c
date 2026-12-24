/* TI TMP112 and TMP102, after the datasheets SBOS473L and SBOS397I. The two have the same
 * registers and differ in accuracy and in the time of a conversion.
 *
 * Left out: the answer to the SMBus alert command, since the runtime calls a part by its
 * own address only; the timeout of a bus that is held for 30 ms; the warming by its own
 * current. */
#include "nh_model.h"

#define REGMAP_PARTS 1 /* "All registers are updated byte by byte" */
#define REGMAP_ADDRESS(first) ((first) & 3)
#include "model/regmap/regmap.h"

enum { RESULT, CONFIG, LOW_LIMIT, HIGH_LIMIT };

/* Of the configuration register. */
enum {
    ONE_SHOT = 0x8000,
    ACTIVE_HIGH = 0x0400,
    INTERRUPTS = 0x0200,
    SHUTDOWN = 0x0100,
    ALERT_BIT = 0x0020,
    EXTENDED = 0x0010,
};
enum { GENERAL_RESET = 0x06 };

/* Typical currents (section 7.4.1). */
#define CONVERTING_AMPS 55e-6
#define WAITING_AMPS 2.6e-6
#define SHUTDOWN_AMPS 0.15e-6

typedef struct chip {
    regmap map;
    nh_time converted, next; /* when that is due, or NH_NEVER */
    uint8_t faults;          /* conversions in a row beyond the limit that counts now */
    bool over;               /* it was too hot, and has not cooled down yet */
    bool pending;            /* an interrupt that nobody has read */
} chip;

/* A knob, whatever somebody has set it to. */
static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

static double magnitude(double v) {
    return v < 0 ? -v : v;
}

/* What section 6.5 allows it to be off by. */
static double accuracy(nh_part *p, double celsius) {
    if (celsius < nh_param(p, PARAM_BEST_FROM) || celsius > nh_param(p, PARAM_BEST_TO))
        return nh_param(p, PARAM_WORST);
    double worst = nh_param(p, PARAM_WORST);
    double error = nh_param(p, PARAM_BEST) + nh_param(p, PARAM_PER_VOLT) * magnitude(nh_volts(p, PIN_VDD) - 3.3);
    return error < worst ? error : worst;
}

static unsigned config(nh_part *p, const chip *c) {
    return (unsigned)regmap_get(p, &c->map, CONFIG);
}

static void update(nh_part *p, chip *c) {
    unsigned now = config(p, c);
    bool inverted = now & ACTIVE_HIGH;
    bool ready = now & SHUTDOWN && c->converted == NH_NEVER;
    now &= ~(unsigned)(ONE_SHOT | ALERT_BIT);
    now |= (ready ? ONE_SHOT : 0) | (c->over == inverted ? ALERT_BIT : 0);
    regmap_set(p, &c->map, CONFIG, now);

    bool active = now & INTERRUPTS ? c->pending : c->over;
    nh_drive(p, PIN_ALERT, active == inverted ? NH_Z : NH_LOW);
    nh_load(p, PIN_VDD, c->converted != NH_NEVER ? CONVERTING_AMPS : now & SHUTDOWN ? SHUTDOWN_AMPS : WAITING_AMPS);
    nh_wake_at(p, c->converted < c->next ? c->converted : c->next);
}

static void convert(nh_part *p, chip *c, bool alone) {
    static const nh_time CYCLE[] = {4 * NH_S, NH_S, NH_S / 4, NH_S / 8};
    double typical = nh_param(p, PARAM_TYPICAL), longest = nh_param(p, PARAM_LONGEST);
    double seconds = typical + knob(p, STIM_SLOWNESS, 0, 1) * (longest - typical);
    c->converted = nh_now(p) + (nh_time)(seconds * (double)NH_S);
    c->next = alone ? NH_NEVER : nh_now(p) + CYCLE[config(p, c) >> 6 & 3];
}

/* In sixteenths of a degree, from the format that the register has now. */
static int read_limit(nh_part *p, const chip *c, unsigned address) {
    int bits = (int16_t)regmap_get(p, &c->map, address);
    return config(p, c) & EXTENDED ? bits / 8 : bits / 16;
}

static void judge(nh_part *p, chip *c, int sixteenths) {
    static const uint8_t FAULTS[] = {1, 2, 4, 6};
    bool beyond = c->over ? sixteenths < read_limit(p, c, LOW_LIMIT) : sixteenths >= read_limit(p, c, HIGH_LIMIT);
    c->faults = beyond ? c->faults + 1 : 0;
    if (c->faults < FAULTS[config(p, c) >> 11 & 3])
        return;
    c->faults = 0;
    c->over = !c->over;
    c->pending = true;
}

static void finish(nh_part *p, chip *c) {
    double celsius = knob(p, STIM_TEMPERATURE, -100, 200);
    celsius += knob(p, STIM_DEVIATION, -10, 10) * accuracy(p, celsius);
    double scaled = celsius * 16;
    int sixteenths = (int)(scaled + (scaled < 0 ? -0.5 : 0.5));
    bool extended = config(p, c) & EXTENDED;
    int most = extended ? 4095 : 2047;
    sixteenths = sixteenths > most ? most : sixteenths < -most - 1 ? -most - 1 : sixteenths;
    regmap_set(p, &c->map, RESULT, (uint16_t)(extended ? sixteenths * 8 | 1 : sixteenths * 16));
    c->converted = NH_NEVER;
    judge(p, c, sixteenths);
    if (config(p, c) & SHUTDOWN)
        c->next = NH_NEVER;
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}

static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    (void)address, (void)value;
    ((chip *)state)->pending = false;
    update(p, state);
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == CONFIG) {
        bool down = value & SHUTDOWN;
        bool was = c->next == NH_NEVER; /* it converts once, or not at all */
        if (down) {
            c->next = NH_NEVER;
            c->pending = false;
        }
        if (value & ONE_SHOT && down && was && c->converted == NH_NEVER)
            convert(p, c, true);
        else if (value & ONE_SHOT && (!down || !was))
            nh_note(p, "a single conversion is asked for before the shutdown, and there is none");
        if (!down && was)
            convert(p, c, false);
    }
    update(p, c);
}

/* ----------------------------------------------------------------- callbacks */

static void reset(nh_part *p, chip *c) {
    regmap_reset(p, &c->map, RESULT);
    c->faults = 0;
    c->over = c->pending = false;
    convert(p, c, false);
    update(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    if (nh_level(p, PIN_ADD0))
        nh_fault(p, "ADD0 is high: it answers at another address then, and this part is described with 0x48");
    reset(p, state);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->converted <= nh_now(p))
        finish(p, c);
    if (c->next <= nh_now(p))
        convert(p, c, false);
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

static bool i2c_general(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    if (byte != GENERAL_RESET)
        return false;
    reset(p, state);
    return true;
}

const nh_model tmp112 = {
    .name = "tmp112",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
    .i2c_general = i2c_general,
};
