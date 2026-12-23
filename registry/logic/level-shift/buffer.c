/* SN74LV1T34: Y is A at the level of VCC, a little later. */
#include "nh_model.h"

/* Typical at 5 V, 15 pF and 25 C. A shorter pulse does not get through. */
#define DELAY (27 * NH_NS / 10)

/* No typical currents are published; these are the limits at 25 C. */
#define QUIET_AMPS 1e-6
#define UNEASY_AMPS 1.35e-3 /* with a high input 2.1 V below VCC */
#define UNEASY_DROP 2.1

/* Slow inputs have arrived by then. */
#define SETTLED NH_US
/* The supply may change while the input stays high. */
#define LOOK_AGAIN (10 * NH_MS)

typedef struct shifter {
    bool passed; /* the last change of A has reached Y */
} shifter;

static void set_output(nh_part *p) {
    nh_drive(p, PIN_Y, nh_level(p, PIN_A) ? NH_HIGH : NH_LOW);
}

/* An input that is high, but not as high as VCC, keeps both transistors of the
 * first stage half open. */
static void set_load(nh_part *p) {
    double drop = nh_level(p, PIN_A) ? nh_volts(p, PIN_VCC) - nh_volts(p, PIN_A) : 0;
    double share = drop <= 0 ? 0 : drop >= UNEASY_DROP ? 1 : drop / UNEASY_DROP;
    nh_load(p, PIN_VCC, QUIET_AMPS + UNEASY_AMPS * share);
}

static void power(nh_part *p, void *state, bool on) {
    shifter *s = state;
    if (!on)
        return;
    s->passed = true;
    set_output(p);
    set_load(p);
}

static void wake(nh_part *p, void *state) {
    shifter *s = state;
    if (!s->passed) {
        s->passed = true;
        set_output(p);
        nh_wake_at(p, nh_now(p) + SETTLED);
        return;
    }
    set_load(p);
    if (nh_level(p, PIN_A))
        nh_wake_at(p, nh_now(p) + LOOK_AGAIN);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    shifter *s = state;
    (void)high; /* asked for when the delay is over */
    if (pin != PIN_A)
        return;
    s->passed = false;
    nh_wake_at(p, nh_now(p) + DELAY);
}

const nh_model buffer = {
    .name = "buffer",
    .state_size = sizeof(shifter),
    .power = power,
    .wake = wake,
    .edge = edge,
};
