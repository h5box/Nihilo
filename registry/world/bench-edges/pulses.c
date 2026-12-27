#include "nh_model.h"

static void wake(nh_part *p, void *state) {
    (void)state;
    nh_time period = (nh_time)(NH_S / nh_stimulus(p, STIM_HERTZ)), now = nh_now(p), at = now % period;
    nh_time falls = (nh_time)(nh_stimulus(p, STIM_DUTY) * (double)period);
    nh_time gap = (nh_time)(nh_stimulus(p, STIM_GAP) * NH_S);
    nh_time edges[4] = {gap, falls, falls + gap, period};
    bool high = falls > gap && at >= gap && at < falls;
    bool low = nh_stimulus(p, STIM_BOTH) > 0.5 ? high : falls > 0 && at >= falls + gap;
    low ^= nh_stimulus(p, STIM_TURNED) > 0.5;
    nh_drive(p, PIN_HI, high ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_LI, low ? NH_HIGH : NH_LOW);
    for (int i = 0; i < 4; i++) {
        if (edges[i] > at) {
            nh_wake_at(p, now - at + edges[i]);
            return;
        }
    }
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

const nh_model pulses_model = {.name = "pulses", .state_size = 1, .power = power, .wake = wake};
