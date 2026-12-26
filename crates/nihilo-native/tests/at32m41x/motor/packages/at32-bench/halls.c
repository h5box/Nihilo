/* Three switches, 120 degrees apart. Artery's project expects 1, 5, 4, 6, 2, 3 of them, H1 the highest bit, each for
 * the 60 degrees around 0, 60, 120 .. of the angle between the magnets and phase U. */
#include "nh_model.h"

#include <math.h>
#include <stdio.h>

#define PAIRS 4
#define TURN 6.283185307179586
#define LOOK (5 * NH_US)

typedef struct {
    int shown;
} halls_state;

static void look(nh_part *p, halls_state *h) {
    static const int ORDER[] = {1, 5, 4, 6, 2, 3};
    double turns = nh_angle(p, PIN_SHAFT) * PAIRS / TURN;
    int now = ORDER[(int)((turns - floor(turns)) * 6 + 0.5) % 6];
    if (now == h->shown)
        return;
    h->shown = now;
    nh_drive(p, PIN_H1, now & 4 ? NH_Z : NH_LOW);
    nh_drive(p, PIN_H2, now & 2 ? NH_Z : NH_LOW);
    nh_drive(p, PIN_H3, now & 1 ? NH_Z : NH_LOW);
}

static void wake(nh_part *p, void *state) {
    look(p, state);
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    if (index == STIM_LOAD)
        nh_torque(p, PIN_SHAFT, nh_speed(p, PIN_SHAFT) < 0 ? value : -value);
    if (index != STIM_LOOK)
        return;
    char text[40];
    snprintf(text, sizeof text, "%.1f rpm\n", nh_speed(p, PIN_SHAFT) * 60 / TURN);
    for (const char *c = text; *c; c++)
        nh_console(p, (uint8_t)*c);
}

const nh_model halls = {
    .name = "halls", .state_size = sizeof(halls_state), .power = power, .wake = wake, .stimulus = stimulus};
