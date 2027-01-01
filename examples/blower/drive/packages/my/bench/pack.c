/* pack.c - closes the way back into the cells, or leaves it to the diode; and the monitor in the handle, which opens
 * the switch at a short circuit and at too much current. */
#include "nh_model.h"

/* The monitor looks without a pause, this one so often: after three looks in a row it was 70 to 105 us, and 105 us are
 * what the sheet of the monitor allows it at the most. */
#define LOOK (35 * NH_US)
#define SHORT_AMPS 33.3
#define SHORT_LOOKS 3
#define MUCH_AMPS 22.2
#define MUCH_S 1.28

typedef struct pack_state {
    int shorts;
    double much; /* s */
    bool open;
} pack_state;

static void apply(nh_part *p, const pack_state *s) {
    nh_tune(p, ELEM_GATE_CLOSED, nh_stimulus(p, STIM_TAKES) >= 0.5 ? 1 : 0);
    nh_tune(p, ELEM_HANDLE_CLOSED, nh_stimulus(p, STIM_CLOSED) >= 0.5 && !s->open ? 1 : 0);
}

static void wake(nh_part *p, void *state) {
    pack_state *s = state;
    const double amps = nh_amps(p, ELEMENT_WIRE);
    s->shorts = amps > SHORT_AMPS ? s->shorts + 1 : 0;
    s->much = amps > MUCH_AMPS ? s->much + LOOK / (double)NH_S : 0;
    if (s->shorts >= SHORT_LOOKS || s->much > MUCH_S) {
        s->open = true;
        nh_note(p, "the switch of the handle opens at %.0f A", amps);
        apply(p, s);
        return;
    }
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    *(pack_state *)state = (pack_state){0};
    apply(p, state);
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)value;
    if (index == STIM_TAKES || index == STIM_CLOSED)
        apply(p, state);
}

const nh_model pack = {
    .name = "pack", .state_size = sizeof(pack_state), .power = power, .wake = wake, .stimulus = stimulus};
