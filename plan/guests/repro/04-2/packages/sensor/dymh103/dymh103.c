/* DAYSENSOR DYMH-103 20 kg stainless-steel miniature button load cell.
 * Full 350 ohm Wheatstone bridge with sensitivity 1.5 mV/V, 0..10 V excitation,
 * thermal zero/span drift (+/-0.1% FS/10 C), non-linearity (+/-0.3% FS), creep,
 * and bridge resistance tempco (+300 ppm/C) to verify ratiometric cancellation.
 */
#include "nh_model.h"

#include <math.h>

#define RANGE 20000.0      /* grams */
#define OHMS 350.0         /* nominal arm resistance at 25 C */
#define R_TEMPCO 300e-6    /* +300 ppm/C foil bridge resistance tempco (estimate) */
#define PER_VOLT 1.5e-3    /* 1.5 mV/V at 20 kg */
#define SAFE 1.5           /* 150% safe overload = 30 kg */
#define HIGHEST_VOLTS 10.0 /* 0..10 V excitation */
#define EVERY (100 * NH_MS)
#define CREEP_S 600.0      /* 95% reached in 30 minutes (estimate) */

typedef struct cell {
    double given_way;
    bool told_load, told_volts;
} cell;

static void update(nh_part *p, cell *c) {
    double load_g = nh_stimulus(p, STIM_LOAD);
    double temp_c = nh_stimulus(p, STIM_TEMPERATURE);
    double share = load_g / RANGE;
    double warm10 = (temp_c - 25.0) / 10.0;
    double r_nom = OHMS * (1.0 + R_TEMPCO * (temp_c - 25.0));

    double gain = (1.0 + 0.10 * nh_stimulus(p, STIM_GAIN_ERROR)) *
                  (1.0 + 0.001 * warm10 * nh_stimulus(p, STIM_GAIN_DRIFT));
    double curve = 4.0 * share * (1.0 - share) * 0.003 * nh_stimulus(p, STIM_BEND);
    double x = PER_VOLT * (gain * (share + curve + c->given_way) +
                           0.02 * nh_stimulus(p, STIM_ZERO) +
                           0.001 * warm10 * nh_stimulus(p, STIM_ZERO_DRIFT));

    nh_tune(p, ELEM_A_OHMS, r_nom * (1.0 - x));
    nh_tune(p, ELEM_B_OHMS, r_nom * (1.0 + x));
    nh_tune(p, ELEM_C_OHMS, r_nom * (1.0 + x));
    nh_tune(p, ELEM_D_OHMS, r_nom * (1.0 - x));

    if (fabs(share) > SAFE && !c->told_load)
        nh_fault(p, "%.0f g on a 20 kg DYMH-103 exceeds 150%% safe overload (30 kg)", load_g);
    c->told_load = fabs(share) > SAFE;
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    update(p, state);
    nh_wake_at(p, nh_now(p) + EVERY);
}

static void wake(nh_part *p, void *state) {
    cell *c = state;
    double most = nh_stimulus(p, STIM_LOAD) / RANGE * 0.001 * nh_stimulus(p, STIM_CREEP) / (1.0 - exp(-3.0));
    c->given_way += (most - c->given_way) * (1.0 - exp(-(double)EVERY / (double)NH_S / CREEP_S));
    double volts = nh_volts(p, PIN_RED) - nh_volts(p, PIN_BLACK);
    bool over = fabs(volts) > HIGHEST_VOLTS * 1.005;
    if (over && !c->told_volts)
        nh_fault(p, "%.2f V excitation on DYMH-103 exceeds 10 V limit", volts);
    c->told_volts = over;
    update(p, c);
    nh_wake_at(p, nh_now(p) + EVERY);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index;
    (void)value;
    update(p, state);
}

const nh_model dymh103 = {
    .name = "dymh103",
    .state_size = sizeof(cell),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
