/* TPS60403: fills a capacitor from the input, then hangs it below ground. Typical values of SLVS324. */
#include "nh_model.h"

#define HALF_PERIOD (2 * NH_US)       /* 250 kHz */
#define SLOW_HALF_PERIOD (10 * NH_US) /* 50 kHz, */
#define SLOW_VOLTS (-1.3)             /* above this at the output */
#define PAUSE (50 * NH_NS)            /* between two switches, an estimate */

enum { STOPPED, FILLS, FILLED, GIVES, GIVEN };

typedef struct chip {
    uint8_t phase;
    double ohms; /* of two switches in a row */
} chip;

/* What figure 11 leaves for two of the four in a row, over the input. That those at CFLY- have a twentieth of it is an
 * estimate: with more the pin would rise by more than its 0.3 V while the capacitor is filled for the first time. */
#define SHARE_N 0.05
static double switch_ohms(double volts) {
    static const double AT[][2] = {{1.8, 3.3}, {2.5, 2.6}, {3.3, 2.1}, {5, 1.5}};
    int i = 1;
    while (i < 3 && volts > AT[i][0])
        i++;
    double part = (volts - AT[i - 1][0]) / (AT[i][0] - AT[i - 1][0]);
    part = part < 0 ? 0 : part > 1 ? 1 : part;
    return AT[i - 1][1] + part * (AT[i][1] - AT[i - 1][1]);
}

static void set(nh_part *p, bool fill, bool give) {
    nh_tune(p, ELEM_FILL_P_CLOSED, fill);
    nh_tune(p, ELEM_FILL_N_CLOSED, fill);
    nh_tune(p, ELEM_GIVE_P_CLOSED, give);
    nh_tune(p, ELEM_GIVE_N_CLOSED, give);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    c->phase = on ? GIVEN : STOPPED;
    set(p, false, false);
    nh_wake_at(p, on ? nh_now(p) + PAUSE : NH_NEVER);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time wait = PAUSE;
    if (c->phase == GIVEN) {
        double ohms = switch_ohms(nh_volts(p, PIN_IN));
        if (ohms > 1.02 * c->ohms || ohms < 0.98 * c->ohms) {
            c->ohms = ohms;
            nh_tune(p, ELEM_FILL_P_RON, (1 - SHARE_N) * ohms);
            nh_tune(p, ELEM_FILL_N_RON, SHARE_N * ohms);
            nh_tune(p, ELEM_GIVE_P_RON, (1 - SHARE_N) * ohms);
            nh_tune(p, ELEM_GIVE_N_RON, SHARE_N * ohms);
        }
    }
    c->phase = c->phase == GIVEN ? FILLS : (uint8_t)(c->phase + 1);
    set(p, c->phase == FILLS, c->phase == GIVES);
    if (c->phase == FILLS || c->phase == GIVES)
        wait = (nh_volts(p, PIN_OUT) > SLOW_VOLTS ? SLOW_HALF_PERIOD : HALF_PERIOD) - PAUSE;
    nh_wake_at(p, nh_now(p) + wait);
}

const nh_model pump = {
    .name = "pump",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
};
