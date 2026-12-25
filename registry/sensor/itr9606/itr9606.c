/* Everlight ITR9606-F slotted optical interrupter, DRX-0000176 Rev.5 (2019/07/20).
 *
 * Models the 940 nm IR emitter and NPN phototransistor across the 5 mm slot:
 *   - Unblocked beam transfers collector current proportional to LED forward current
 *     (0.5..10 mA at IF = 20 mA, VCE = 5 V, page 2), scaled by the `gain` stimulus.
 *   - Blocked beam leaves only dark current (10 nA typical, 100 nA max at 20 V, page 2).
 *   - Switching response: 15 us rise/fall time (page 2).
 *   - Absolute maximum rating guards (page 2 & derating curve page 3):
 *       IF <= 50 mA (derated linearly above 25 C to 0 at 100 C), VR <= 5 V,
 *       VCE <= 30 V, VEC <= 5 V, IC <= 20 mA, emitter Pd <= 75 mW, collector Pd <= 75 mW.
 *
 * Left out: partial slot occlusion geometry and ambient IR leakage.
 */
#include "nh_model.h"
#include <math.h>

#define STEP_TIME (15 * NH_US) /* tr = tf = 15 us typical (page 2) */
#define DARK_AMPS 10e-9
#define MAX_IF_25C 50e-3
#define MAX_VR 5.0
#define MAX_VCE 30.0
#define MAX_VEC 5.0
#define MAX_IC 20e-3
#define MAX_PD_DIE 75e-3

typedef struct itr_state {
    double amps;
    bool over_if;
    bool told;
} itr_state;

static void check_limits(nh_part *p, itr_state *s, double i_led, double i_col) {
    if (s->told)
        return;
    double v_ak = nh_volts(p, PIN_A) - nh_volts(p, PIN_K);
    double v_ce = nh_volts(p, PIN_C) - nh_volts(p, PIN_E);
    double temp_c = nh_stimulus(p, STIM_TEMPERATURE);
    /* Page 3 derating curve: 50 mA up to 25 C, linear drop to 0 mA at 100 C. */
    double max_if = temp_c <= 25.0 ? MAX_IF_25C : MAX_IF_25C * fmax(0.0, (100.0 - temp_c) / 75.0);
    double pd_led = i_led > 0.0 && v_ak > 0.0 ? i_led * v_ak : 0.0;
    double pd_col = i_col > 0.0 && v_ce > 0.0 ? i_col * v_ce : 0.0;

    s->told = true;
    if (v_ak < -MAX_VR)
        nh_fault(p, "%.1f V reverse across ITR9606 emitter (absolute maximum is 5 V)", -v_ak);
    else if (v_ce > MAX_VCE || v_ce < -MAX_VEC)
        nh_fault(p, "%.1f V across ITR9606 phototransistor (bears 30 V forward, 5 V reverse)", v_ce);
    else if (i_led > max_if && s->over_if)
        nh_fault(p, "%.1f mA through ITR9606 emitter exceeds %.1f mA limit at %.0f C", i_led * 1e3, max_if * 1e3,
                 temp_c);
    else if (i_col > MAX_IC)
        nh_fault(p, "%.1f mA collector current exceeds ITR9606 20 mA maximum", i_col * 1e3);
    else if (pd_led > MAX_PD_DIE)
        nh_fault(p, "%.0f mW in ITR9606 emitter exceeds 75 mW dissipation limit", pd_led * 1e3);
    else if (pd_col > MAX_PD_DIE)
        nh_fault(p, "%.0f mW in ITR9606 phototransistor exceeds 75 mW dissipation limit", pd_col * 1e3);
    else
        s->told = false;

    s->over_if = i_led > max_if;
}

static void update(nh_part *p, itr_state *s) {
    double i_led = nh_amps(p, ELEMENT_LED);
    double i_col = nh_amps(p, ELEMENT_DETECTOR);
    check_limits(p, s, i_led, i_col);

    double blocked = nh_stimulus(p, STIM_BLOCKED);
    double gain_ma = nh_stimulus(p, STIM_GAIN);
    double target = DARK_AMPS;
    if (blocked < 0.5 && i_led > 0.0)
        target += (gain_ma * 1e-3) * (i_led / 20e-3);

    if (fabs(target - s->amps) > 1e-3 * fmax(s->amps, 1e-9)) {
        s->amps = target;
        nh_tune(p, ELEM_DETECTOR_AMPS, target);
    }
    nh_wake_at(p, nh_now(p) + STEP_TIME);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        update(p, state);
}

static void wake(nh_part *p, void *state) {
    update(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index;
    (void)value;
    nh_wake_at(p, nh_now(p) + STEP_TIME);
}

const nh_model itr9606_model = {
    .name = "itr9606",
    .state_size = sizeof(itr_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
