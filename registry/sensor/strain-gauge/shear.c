/* Bonded Constantan 4-element +/-45 deg shear/torque full-bridge gauge (Micro-Measurements CEA-250USA).
 *
 * Models R = R0 * (1 + tolerance) * (1 +/- GF * strain) across the four 350 ohm foil grids and
 * faults beyond +/-5% static strain (Doc. 2601-EN p. 1). Left out: transverse sensitivity,
 * thermal apparent strain, and fatigue. */
#include "nh_model.h"

#include <math.h>

#define R_NOM 350.0
#define LIMIT_CEA 50000.0 /* +/-5% = +/-50000 microstrain (Doc. 2601-EN p. 1) */

typedef struct gauge_state {
    bool told;
} gauge_state;

static void update_shear(nh_part *p, gauge_state *g) {
    double ue = nh_stimulus(p, STIM_STRAIN);
    double gf = nh_stimulus(p, STIM_GF);
    double tol = nh_stimulus(p, STIM_TOLERANCE);
    double r0 = R_NOM * (1.0 + tol);
    double d = gf * ue * 1e-6;
    double r_pos = r0 * (1.0 + d);
    double r_neg = r0 * (1.0 - d);
    if (r_pos < 1.0)
        r_pos = 1.0;
    if (r_neg < 1.0)
        r_neg = 1.0;
    nh_tune(p, ELEM_R_TL_OHMS, r_pos);
    nh_tune(p, ELEM_R_BL_OHMS, r_neg);
    nh_tune(p, ELEM_R_TR_OHMS, r_neg);
    nh_tune(p, ELEM_R_BR_OHMS, r_pos);
    bool over = fabs(ue) > LIMIT_CEA;
    if (over && !g->told)
        nh_fault(p, "%.0f microstrain exceeds CEA-250USA +/-50000 microstrain (+/-5%%) limit", ue);
    g->told = over;
}

static void shear_power(nh_part *p, void *state, bool on) {
    if (on)
        update_shear(p, state);
}

static void shear_stimulus(nh_part *p, void *state, int index, double value) {
    (void)index;
    (void)value;
    update_shear(p, state);
}

const nh_model shear_bridge = {
    .name = "shear-bridge",
    .state_size = sizeof(gauge_state),
    .power = shear_power,
    .stimulus = shear_stimulus,
};
