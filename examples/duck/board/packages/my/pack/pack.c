/* The protection in the pack: opens for too much current or too few volts, takes no more when it is too full, and says
 * so. */
#include "nh_model.h"

#define TICK (200 * NH_US)

typedef struct {
    uint16_t over, under, full;
    bool open, sated, was_out, slept;
} guard;

static void say(nh_part *p, const char *text) {
    while (*text)
        nh_console(p, (uint8_t)*text++);
}
/* Open, it pulls its two terminals together with some 300 kohm: so they show no volts, and a charger is noticed. */
static void set(nh_part *p, guard *g, bool open) {
    g->open = open;
    nh_tune(p, ELEM_FETS_CLOSED, !open);
    nh_tune(p, ELEM_PULLS_CLOSED, open);
}
/* Too full: nothing goes in any more, everything comes out through the body diode of the transistor that has closed. */
static void sates(nh_part *p, guard *g, bool sated) {
    g->sated = sated;
    nh_tune(p, ELEM_FETS_CLOSED, !sated);
    nh_tune(p, ELEM_FULL_CLOSED, sated);
    say(p, sated ? "pack takes no more: too many volts\r\n" : "pack takes charge again\r\n");
}
static void opens(nh_part *p, guard *g, const char *why) {
    nh_tune(p, ELEM_FULL_CLOSED, false);
    g->sated = false;
    set(p, g, true);
    say(p, "PACK OPENS: "), say(p, why), say(p, "\r\n");
}

static void sleeps(nh_part *p, guard *g) {
    if (!g->slept && nh_stimulus(p, STIM_ASLEEP) > 0.5)
        g->slept = true, set(p, g, true);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    sleeps(p, state);
    nh_wake_at(p, nh_now(p) + TICK);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    if (index != STIM_SINKS)
        return;
    nh_lean(p, ELEM_CELLS_V0, -value);
    nh_lean(p, ELEM_CELLS_V20, -value);
    nh_lean(p, ELEM_CELLS_V40, -value);
    nh_lean(p, ELEM_CELLS_V60, -value);
    nh_lean(p, ELEM_CELLS_V80, -value);
    nh_lean(p, ELEM_CELLS_V100, -value);
}

static void wake(nh_part *p, void *state) {
    guard *g = state;
    double amps = nh_amps(p, ELEMENT_FETS) + nh_amps(p, ELEMENT_GIVES), volts = nh_volts(p, PIN_P);
    bool out = nh_stimulus(p, STIM_PLUGGED) < 0.5;
    sleeps(p, g);
    if (g->open) {
        /* A charger, or a plug that has been out, closes it again. */
        if ((g->was_out && !out) || volts > 9) {
            set(p, g, false);
            g->over = g->under = g->full = 0;
            say(p, "pack closes\r\n");
        }
    } else if (!out) {
        g->over = (uint16_t)(amps > nh_param(p, PARAM_LIMIT) ? g->over + 1 : 0);
        g->under = (uint16_t)(volts + 0.02 * amps < 8.25 && amps > -0.02 ? g->under + 1
                                                                         : 0); /* what charges it may always flow */
        g->full = (uint16_t)(volts > 12.85 && amps < -0.02 ? g->full + 1 : 0);
        if (g->over >= 10)
            opens(p, g, "more than 15 A");
        else if (g->under >= 500)
            opens(p, g, "a cell is empty");
        else if (g->sated ? volts < 12.55 : g->full >= 5000)
            sates(p, g, !g->sated);
    }
    g->was_out = out;
    nh_wake_at(p, nh_now(p) + TICK);
}

const nh_model pack = {
    .name = "pack of three cells", .state_size = sizeof(guard), .power = power, .stimulus = stimulus, .wake = wake};
