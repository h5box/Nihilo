#include "nh_model.h"

static void wake(nh_part *p, void *state) {
    (void)state;
    static const int H[3] = {PIN_HA, PIN_HB, PIN_HC}, L[3] = {PIN_LA, PIN_LB, PIN_LC};
    static const int SHARE[3] = {STIM_A, STIM_B, STIM_C};
    nh_time period = (nh_time)(NH_S / nh_stimulus(p, STIM_HERTZ)), at = nh_now(p) % period;
    nh_time begin = nh_now(p) - at, next = begin + period;
    bool six = nh_stimulus(p, STIM_SIX) > 0.5;
    unsigned driven = (unsigned)nh_stimulus(p, STIM_PHASES);
    for (int k = 0; k < 3; k++) {
        nh_time half = (nh_time)(nh_stimulus(p, SHARE[k]) * (double)period / 2);
        nh_time rises = period / 2 - half, falls = period / 2 + half;
        bool high = at >= rises && at < falls, on = driven >> k & 1;
        nh_drive(p, H[k], high && on ? NH_HIGH : NH_LOW);
        nh_drive(p, L[k], on && (!six || !high) ? NH_HIGH : NH_LOW);
        if (at < rises && begin + rises < next)
            next = begin + rises;
        else if (at >= rises && at < falls && begin + falls < next)
            next = begin + falls;
    }
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model pulses_model = {.name = "pulses", .state_size = 1, .power = power, .wake = wake};
