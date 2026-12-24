/* WCH CH221K, after the CH224 datasheet, version 2.1. What it does on the CC wire is in
 * model/usbpd/sink.h.
 *
 * The datasheet does not say what it does when the charger lacks the voltage: here it takes the next
 * lower one, and PG stays open because the voltage asked for is not there. */
#include "nh_model.h"

#include "model/usbpd/sink.h"

/* An estimate: the datasheet gives the resistors at CFG (page 11), not how they are read. The bounds
 * are halfway between two of them, by their ratio. */
#define PROBE_VOLTS 3.0
#define PROBE_OHMS 100e3
static const struct {
    double below, volts;
} RESISTORS[] = {{14.1e3, 5}, {30.7e3, 9}, {68.6e3, 12}, {141e3, 15}};

/* An estimate: how long it waits for offers of the charger. */
#define LOOK_AGAIN (10 * NH_MS)
#define PATIENCE (500 * NH_MS)

typedef struct chip {
    sink sink;
    nh_time look;
    double volts; /* wanted */
} chip;

static double wanted(nh_part *p) {
    double volts = nh_volts(p, PIN_CFG);
    double ohms = volts < PROBE_VOLTS - 0.01 ? PROBE_OHMS * volts / (PROBE_VOLTS - volts) : 1e9;
    for (unsigned i = 0; i < sizeof RESISTORS / sizeof RESISTORS[0]; i++)
        if (ohms < RESISTORS[i].below)
            return RESISTORS[i].volts;
    return 20;
}

static unsigned sink_choose(nh_part *p, void *state, const sink *s, double *amps) {
    (void)p;
    return sink_highest(s, ((const chip *)state)->volts, amps);
}

static void sink_changed(nh_part *p, void *state) {
    const chip *c = state;
    const sink *s = &c->sink;
    bool there = s->phase == SINK_HAS || s->phase == SINK_PLAIN;
    bool good = there && c->volts - sink_volts(s) < 0.01;
    nh_drive(p, PIN_PG, good ? NH_LOW : NH_Z);
    if (s->phase == SINK_HAS && !good)
        nh_note(p, "%.0f V are wanted, and the charger has %.0f V", c->volts, sink_volts(s));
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

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    nh_tune(p, ELEM_PROBE_VOLTS, PROBE_VOLTS);
    c->volts = 5;
    c->look = nh_now(p) + LOOK_AGAIN;
    sink_power(p, state, &c->sink);
    next_wake(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (nh_now(p) >= c->look) {
        double volts = wanted(p);
        c->look = nh_now(p) + LOOK_AGAIN;
        if (volts != c->volts) {
            c->volts = volts;
            if (c->sink.phase == SINK_HAS)
                sink_ask(p, state, &c->sink);
        }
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

const nh_model ch221k = {
    .name = "ch221k",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
