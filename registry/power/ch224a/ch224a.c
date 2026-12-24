/* WCH CH224A, after the CH224 datasheet, version 2.0. What it does on the CC wire is in
 * model/usbpd/sink.h.
 *
 * The datasheet does not say what it does when the charger lacks the voltage: here it takes the next
 * lower one, and PG stays open because the voltage asked for is not there. 28 V belongs to the extended
 * range, which the messages of this model do not have, so it gets 20 V at most.
 * Left out: the other charging protocols on DP and DM, and the chip in the cable that it can play. */
#include "nh_model.h"

#include "model/regmap/regmap.h"
#include "model/usbpd/sink.h"

enum { STATUS = 0x09, VOLTAGE = 0x0a, CURRENT = 0x50 };
enum { PD_ACTIVE = 0x08 };

/* An estimate: the datasheet gives the resistors at CFG1 (table 5-1), not how they are read. The bounds
 * are halfway between two of them, by their ratio. */
#define PROBE_VOLTS 3.3
#define PROBE_OHMS 100e3
#define INNER_VOLTS 3.3
static const struct {
    double below, volts;
} RESISTORS[] = {{12.8e3, 9}, {36.7e3, 12}, {82e3, 15}, {159e3, 20}, {400e3, 28}};
/* Less counts as tied to ground: the levels of CFG2 and CFG3 decide then. */
#define GROUNDED 2e3
/* Of register 0x0a. */
static const double CODES[] = {5, 9, 12, 15, 20, 28};

/* Typical, table 8.2.1. An estimate: how long it waits for offers of the charger. */
#define RUN_AMPS 1.8e-3
#define LOOK_AGAIN (10 * NH_MS)
#define PATIENCE (500 * NH_MS)

typedef struct chip {
    regmap map;
    sink sink;
    nh_time look;
    double volts; /* wanted */
    bool levels;  /* CFG1 to CFG3 are levels, not a resistor and a bus */
    bool told;    /* by I2C, which goes before the resistor */
} chip;

static double wanted(nh_part *p, const chip *c, bool *levels) {
    double volts = nh_volts(p, PIN_CFG1);
    double ohms = volts < PROBE_VOLTS - 0.01 ? PROBE_OHMS * volts / (PROBE_VOLTS - volts) : 1e9;
    *levels = ohms < GROUNDED;
    if (*levels) {
        bool two = nh_level(p, PIN_CFG2_SCL), three = nh_level(p, PIN_CFG3_SDA);
        return two ? (three ? 20 : 28) : three ? 12 : 9;
    }
    if (c->told)
        return c->volts;
    for (unsigned i = 0; i < sizeof RESISTORS / sizeof RESISTORS[0]; i++)
        if (ohms < RESISTORS[i].below)
            return RESISTORS[i].volts;
    return 5;
}

static unsigned sink_choose(nh_part *p, void *state, const sink *s, double *amps) {
    (void)p;
    return sink_highest(s, ((const chip *)state)->volts, amps);
}

static void sink_changed(nh_part *p, void *state) {
    chip *c = state;
    const sink *s = &c->sink;
    bool has = s->phase == SINK_HAS;
    double lacks = c->volts - sink_volts(s);
    bool good = (has || s->phase == SINK_PLAIN) && lacks < 0.01;
    nh_drive(p, PIN_PG, good ? NH_LOW : NH_Z);
    regmap_set(p, &c->map, STATUS, has ? PD_ACTIVE : 0);
    regmap_set(p, &c->map, CURRENT, has ? (uint64_t)(s->amps / 0.05 + 0.5) : 0);
    if (has && !good && !s->line.waits)
        nh_note(p, "%.0f V are wanted, and the charger has %.0f V", c->volts, sink_volts(s));
}

static void want(nh_part *p, chip *c, double volts) {
    if (volts == c->volts)
        return;
    c->volts = volts;
    if (c->sink.phase == SINK_HAS)
        sink_ask(p, c, &c->sink);
}

static void next_wake(nh_part *p, const chip *c) {
    nh_time t = sink_due(&c->sink);
    nh_wake_at(p, c->look < t ? c->look : t);
}

static void usbpd_heard(nh_part *p, void *state, unsigned kind, const uint32_t *objects, unsigned count) {
    sink_heard(p, state, &((chip *)state)->sink, kind, objects, count);
}
static void usbpd_sent(nh_part *p, void *state, unsigned kind) {
    sink_sent(p, &((chip *)state)->sink, kind);
}
static void usbpd_lost(nh_part *p, void *state, unsigned kind) {
    sink_lost(p, state, &((chip *)state)->sink, kind);
}
static void usbpd_reset(nh_part *p, void *state) {
    sink_reset(p, state, &((chip *)state)->sink);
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
    if (address != VOLTAGE)
        return;
    if (value >= sizeof CODES / sizeof CODES[0]) {
        nh_fault(p, "%u is written to 0x0a: PPS and AVS belong to the CH224Q", (unsigned)value);
        return;
    }
    c->told = true;
    want(p, c, CODES[value]);
    next_wake(p, c);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    regmap_reset(p, &c->map, VOLTAGE);
    nh_tune(p, ELEM_PROBE_VOLTS, PROBE_VOLTS);
    nh_tune(p, ELEM_PULL2_VOLTS, INNER_VOLTS);
    nh_tune(p, ELEM_PULL3_VOLTS, INNER_VOLTS);
    nh_load(p, PIN_VHV, RUN_AMPS);
    c->volts = 5;
    /* The probe and the pull-ups are there from now on: the first look comes later. */
    c->look = nh_now(p) + LOOK_AGAIN;
    sink_power(p, state, &c->sink);
    next_wake(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (nh_now(p) >= c->look) {
        want(p, c, wanted(p, c, &c->levels));
        c->look = nh_now(p) + LOOK_AGAIN;
    }
    sink_wake(p, state, &c->sink, PATIENCE);
    next_wake(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    (void)high;
    usbpd_edge(p, state, &c->sink.line, pin);
    next_wake(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
    return !c->levels && regmap_start(p, state, &c->map, read);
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

const nh_model ch224a = {
    .name = "ch224a",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
