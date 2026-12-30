/* A rotor, and an encoder with 2048 lines on its shaft, whose A comes before B when the angle grows. The moment of
 * inertia and the friction are made up. */
#include "nh_model.h"
#include <math.h>
#include <stdio.h>

#ifndef PIN_A
static void power(nh_part *p, void *state, bool on) {
    (void)state, (void)on;
    nh_inertia(p, PIN_SHAFT, 1e-4);
    nh_friction(p, PIN_SHAFT, nh_param(p, PARAM_DRY), nh_param(p, PARAM_DRAG));
}
const nh_model rotor = {.name = "rotor", .power = power};
#else
#define COUNTS 8192
#define LOOK (5 * NH_US)

typedef struct {
    int64_t count;
} turning;

static int64_t counts(nh_part *p) {
    return (int64_t)floor(nh_angle(p, PIN_SHAFT) / 6.283185307179586 * COUNTS);
}
static void show(nh_part *p, int64_t count) {
    int quarter = (int)(count & 3);
    nh_drive(p, PIN_A, quarter == 1 || quarter == 2 ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_B, quarter >= 2 ? NH_HIGH : NH_LOW);
}
static void power(nh_part *p, void *state, bool on) {
    turning *t = state;
    if (!on)
        return;
    t->count = counts(p);
    show(p, t->count);
    nh_wake_at(p, nh_now(p) + LOOK);
}
static void wake(nh_part *p, void *state) {
    turning *t = state;
    int64_t now = counts(p), step = now - t->count;
    if (step > 1 || step < -1)
        nh_fault(p, "%lld counts in 5 us", (long long)step);
    if (step)
        show(p, t->count = now);
    nh_wake_at(p, nh_now(p) + LOOK);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)value;
    char text[80];
    if (index == STIM_LOOK) {
        snprintf(text, sizeof text, "%.4f turns %.4f turns/s\n", nh_angle(p, PIN_SHAFT) / 6.283185307179586,
                 nh_speed(p, PIN_SHAFT) / 6.283185307179586);
        for (const char *c = text; *c; c++)
            nh_console(p, (uint8_t)*c);
    }
}
const nh_model line_encoder = {
    .name = "turning", .state_size = sizeof(turning), .power = power, .wake = wake, .stimulus = stimulus};
#endif
