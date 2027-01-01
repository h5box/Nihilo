#include "nh_math.h"
#include "nh_model.h"

#define QUARTER 1.5707963267948966
#define FULL_STEP (QUARTER / 50) /* 1.8 degrees */
#define STEP (50 * NH_US)

typedef struct bench {
    double at;
} bench;

static void wake(nh_part *p, void *state) {
    bench *b = state;
    double to = nh_stimulus(p, STIM_TO), most = nh_stimulus(p, STIM_HERTZ) * (double)STEP / NH_S;
    double away = to - b->at, volts = nh_stimulus(p, STIM_VOLTS);
    b->at = away > most ? b->at + most : away < -most ? b->at - most : to;
    nh_tune(p, ELEM_A_VOLTS, volts * nh_cos(b->at * QUARTER));
    nh_tune(p, ELEM_B_VOLTS, volts * nh_sin(b->at * QUARTER));
    nh_torque(p, PIN_SHAFT, -nh_stimulus(p, STIM_NM));
    nh_tune(p, ELEM_PLACE_VOLTS, nh_angle(p, PIN_SHAFT) / FULL_STEP);
    nh_tune(p, ELEM_AMPS_VOLTS, -nh_amps(p, ELEMENT_A));
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, nh_stimulus(p, STIM_KGM2));
    wake(p, state);
}

const nh_model bench_stepper = {.name = "bench stepper", .state_size = sizeof(bench), .power = power, .wake = wake};
