#include "nh_model.h"

#include <stdio.h>

#define TURN 6.283185307179586

typedef struct laps {
    double angle;
    nh_time since;
    bool begun;
} laps;

static void stimulus(nh_part *p, void *state, int index, double value) {
    laps *l = state;
    (void)value;
    if (index != STIM_LOOK)
        return;
    double angle = nh_angle(p, PIN_SHAFT);
    nh_time now = nh_now(p);
    if (l->begun) {
        char text[40];
        double minutes = (double)(now - l->since) / NH_S / 60;
        snprintf(text, sizeof text, "%.1f rpm\n", (angle - l->angle) / TURN / minutes);
        for (const char *c = text; *c; c++)
            nh_console(p, (uint8_t)*c);
    }
    *l = (laps){angle, now, true};
}

const nh_model laps_model = {.name = "laps", .state_size = sizeof(laps), .stimulus = stimulus};
