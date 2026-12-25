/* Bonded Constantan linear metal-foil strain gauge (Micro-Measurements C4A-235SL).
 *
 * Models R = R0 * (1 + tolerance) * (1 + GF * strain) and faults beyond +/-3% static strain
 * (Doc. 11409 p. 1). Left out: transverse sensitivity, thermal apparent strain, and fatigue. */
#include "nh_model.h"

#include <math.h>

#define R_NOM 350.0
#define LIMIT_C4A 30000.0 /* +/-3% = +/-30000 microstrain (Doc. 11409 p. 1) */

typedef struct gauge_state {
    bool told;
} gauge_state;

static void update_linear(nh_part *p, gauge_state *g) {
    double ue = nh_stimulus(p, STIM_STRAIN);
    double gf = nh_stimulus(p, STIM_GF);
    double tol = nh_stimulus(p, STIM_TOLERANCE);
    double r = R_NOM * (1.0 + tol) * (1.0 + gf * ue * 1e-6);
    if (r < 1.0)
        r = 1.0;
    nh_tune(p, ELEM_GRID_OHMS, r);
    bool over = fabs(ue) > LIMIT_C4A;
    if (over && !g->told)
        nh_fault(p, "%.0f microstrain exceeds C4A-235SL +/-30000 microstrain (+/-3%%) limit", ue);
    g->told = over;
}

static void lin_power(nh_part *p, void *state, bool on) {
    if (on)
        update_linear(p, state);
}

static void lin_stimulus(nh_part *p, void *state, int index, double value) {
    (void)index;
    (void)value;
    update_linear(p, state);
}

const nh_model linear_gauge = {
    .name = "linear-gauge",
    .state_size = sizeof(gauge_state),
    .power = lin_power,
    .stimulus = lin_stimulus,
};
