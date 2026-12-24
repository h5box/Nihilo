#include "nh_model.h"

static void answer(nh_part *p) {
    nh_drive(p, PIN_Y, nh_level(p, PIN_A) && nh_level(p, PIN_B) ? NH_HIGH : NH_LOW);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        answer(p);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state, (void)pin, (void)high;
    answer(p);
}

const nh_model and_gate = {.name = "and", .power = power, .edge = edge};
