#include "nh_model.h"

static void wake(nh_part *p, void *state) {
    (void)state;
    static const int PINS[2] = {PIN_IN1, PIN_IN2}, SHARES[2] = {STIM_ONE, STIM_TWO};
    nh_time period = (nh_time)(NH_S / nh_stimulus(p, STIM_HERTZ)), at = nh_now(p) % period;
    nh_time next = nh_now(p) - at + period;
    for (int i = 0; i < 2; i++) {
        nh_time falls = (nh_time)(nh_stimulus(p, SHARES[i]) * (double)period);
        nh_drive(p, PINS[i], at < falls ? NH_HIGH : NH_LOW);
        if (at < falls && next > nh_now(p) - at + falls)
            next = nh_now(p) - at + falls;
    }
    nh_drive(p, PIN_EN, nh_stimulus(p, STIM_ON) > 0.5 ? NH_HIGH : NH_LOW);
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model hands_model = {.name = "hands", .state_size = 1, .power = power, .wake = wake};
