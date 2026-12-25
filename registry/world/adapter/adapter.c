/* A power brick that gives up under too much load and tries again, at the end of a cable. */
#include "nh_model.h"

#define TICK (200 * NH_US)
#define PATIENCE (20 * NH_MS)
#define PAUSE (200 * NH_MS)
#define MORE 1.25
#define HEADROOM 1.0 /* V */
#define HENRIES_PER_METRE 1e-6
#define OHMS_PER_METRE 0.042
#define LEAST_METRES 0.01 /* the plug alone */

typedef struct adapter_state {
    nh_time overload; /* since when, or NH_NEVER */
    nh_time until;    /* when it tries again, or 0 */
} adapter_state;

static void look(nh_part *p, adapter_state *s) {
    nh_time now = nh_now(p);
    bool plugged = nh_stimulus(p, STIM_MAINS) > 0.5, gives_up = nh_param(p, PARAM_HICCUP) > 0.5;
    double limit = nh_param(p, PARAM_AMPS) * (gives_up ? MORE : 1);
    if (!plugged)
        s->until = 0;
    bool on = plugged && now >= s->until;
    if (!on || !gives_up || nh_amps(p, ELEMENT_CONVERTER) < 0.98 * limit)
        s->overload = NH_NEVER;
    else if (s->overload == NH_NEVER)
        s->overload = now;
    else if (now >= s->overload + PATIENCE) {
        nh_note(p, "more than %.3g A for 20 ms: it gives up and tries again after 0.2 s", limit);
        s->until = now + PAUSE;
        s->overload = NH_NEVER;
        on = false;
    }
    nh_tune(p, ELEM_CONVERTER_LIMIT, limit);
    nh_tune(p, ELEM_MAINS_VOLTS, plugged ? nh_stimulus(p, STIM_LEVEL) + HEADROOM : 0);
    nh_tune(p, ELEM_ON_VOLTS, on ? 2 : 0);
    nh_tune(p, ELEM_SINK_CLOSED, on && nh_param(p, PARAM_SINKS) > 0.5);
    nh_tune(p, ELEM_PLUG_CLOSED, nh_stimulus(p, STIM_CONNECTED) > 0.5);
    nh_wake_at(p, now + TICK);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    double metres = nh_param(p, PARAM_CABLE);
    metres = metres > LEAST_METRES ? metres : LEAST_METRES;
    nh_tune(p, ELEM_LINE_HENRIES, metres * HENRIES_PER_METRE);
    nh_tune(p, ELEM_LINE_DCR, metres * OHMS_PER_METRE);
    ((adapter_state *)state)->overload = NH_NEVER;
    look(p, state);
}

static void wake(nh_part *p, void *state) {
    look(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index, (void)value;
    look(p, state);
}

const nh_model adapter = {
    .name = "adapter",
    .state_size = sizeof(adapter_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
