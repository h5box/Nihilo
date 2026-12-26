/* HC-SR04, after the document of ElecFreaks: a pulse of 10 us at TRIG, eight periods of 40 kHz, and ECHO is high for as
 * long as the sound is under way.
 *
 * Not in the document, and estimates: how long after the pulse ECHO rises, and that it falls after 38 ms when nothing
 * comes back. Left out: angles, small and soft things, and echoes of the sound before that come late, for which
 * the document wants 60 ms from one pulse to the next. */
#include "nh_model.h"

#define SHORTEST (10 * NH_US)
#define BURST (450 * NH_US)
#define NOTHING (38 * NH_MS)
#define FARTHEST 4.0 /* m */
#define WRONG 3e-3   /* m */

typedef enum { READY, SENDING, LISTENING } doing;

typedef struct module {
    nh_time rose;
    doing doing;
} module;

static void power(nh_part *p, void *state, bool on) {
    module *m = state;
    if (!on)
        return;
    m->doing = READY;
    m->rose = NH_NEVER;
    nh_drive(p, PIN_ECHO, NH_LOW);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    module *m = state;
    (void)pin;
    if (high) {
        m->rose = nh_now(p);
        return;
    }
    if (m->rose == NH_NEVER || m->doing != READY)
        return;
    if (nh_now(p) - m->rose < SHORTEST) {
        nh_note(p, "the pulse at TRIG is shorter than 10 us");
        return;
    }
    m->doing = SENDING;
    nh_wake_at(p, nh_now(p) + BURST);
}

static void wake(nh_part *p, void *state) {
    module *m = state;
    if (m->doing == LISTENING) {
        m->doing = READY;
        nh_drive(p, PIN_ECHO, NH_LOW);
        return;
    }
    m->doing = LISTENING;
    nh_drive(p, PIN_ECHO, NH_HIGH);
    double metres = nh_stimulus(p, STIM_DISTANCE);
    /* m/s in dry air */
    double sound = 331.3 + 0.606 * nh_stimulus(p, STIM_TEMPERATURE);
    double way = 2 * (metres + WRONG * nh_stimulus(p, STIM_ERROR));
    nh_wake_at(p, nh_now(p) + (metres > FARTHEST ? NOTHING : (nh_time)(way / sound * NH_S)));
}

const nh_model hcsr04 = {.name = "HC-SR04", .state_size = sizeof(module), .power = power, .edge = edge, .wake = wake};
