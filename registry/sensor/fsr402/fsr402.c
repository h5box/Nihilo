/* Interlink Electronics FSR 402 (P/N 30-81794) after PDS-10004-C (Rev C), pp. 2-3.
 *
 * Log-log interpolation through the datasheet reference force-resistance curve (p. 3):
 *   unloaded (<0.15 N): >10 Mohm (modeled as 10 Mohm)
 *   0.20 N (~20 g):     100 kohm
 *   1.00 N (~100 g):     10 kohm
 *   5.00 N (~500 g):      3 kohm
 *   9.81 N (1000 g):    1.7 kohm
 *   19.62 N (2000 g):   1.0 kohm
 * Standing load durability on p. 2 is specified at 2.5 kg (~24.5 N); forces above 25 N fault.
 */
#include "nh_model.h"
#include <math.h>

typedef struct {
    bool over_force_reported;
} fsr402_state;

static double resistance_for_force(double force_n) {
    static const double f_pts[6] = {0.15, 0.20, 1.00, 5.00, 9.81, 19.62};
    static const double r_pts[6] = {10e6, 100e3, 10e3, 3.0e3, 1.7e3, 1.0e3};

    if (force_n <= f_pts[0])
        return r_pts[0];
    if (force_n >= f_pts[5]) {
        /* Gentle continuation above 20 N down toward ~600 ohm (estimate beyond p. 3 plot). */
        double slope = log(r_pts[5] / r_pts[4]) / log(f_pts[5] / f_pts[4]);
        double r = r_pts[5] * pow(force_n / f_pts[5], slope);
        return r < 500.0 ? 500.0 : r;
    }
    for (int i = 0; i < 5; i++) {
        if (force_n <= f_pts[i + 1]) {
            double t = log(force_n / f_pts[i]) / log(f_pts[i + 1] / f_pts[i]);
            return r_pts[i] * pow(r_pts[i + 1] / r_pts[i], t);
        }
    }
    return r_pts[5];
}

static void update(nh_part *p, fsr402_state *st) {
    double f = nh_stimulus(p, STIM_FORCE);
    double spread = nh_stimulus(p, STIM_SPREAD);
    if (f > 25.0) {
        if (!st->over_force_reported) {
            nh_fault(p, "applied force %.2f N exceeds 25 N standing load limit (2.5 kg, p. 2)", f);
            st->over_force_reported = true;
        }
    } else {
        st->over_force_reported = false;
    }
    double r = resistance_for_force(f) * (1.0 + 0.06 * spread);
    if (r < 200.0)
        r = 200.0;
    nh_tune(p, ELEM_SENSE_OHMS, r);
}

static void power(nh_part *p, void *state, bool on) {
    fsr402_state *st = state;
    st->over_force_reported = false;
    if (on)
        update(p, st);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)value;
    if (index == STIM_FORCE || index == STIM_SPREAD)
        update(p, state);
}

const nh_model fsr402 = {
    .name = "fsr402",
    .state_size = sizeof(fsr402_state),
    .power = power,
    .stimulus = stimulus,
};
