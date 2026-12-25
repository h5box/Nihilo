/* TI REF3425T (SBAS804G): models initial +/-0.05% accuracy and +/-6 ppm/C temperature drift. */
#include "nh_model.h"

#define V_NOM 2.5
#define INIT_ERR 0.0005 /* +/-0.05% max at 25 C (p. 6) */
#define DRIFT_MAX 6e-6  /* 6 ppm/C max over -40..125 C (p. 6) */
#define CHECK_EVERY (10 * NH_MS)

static void update(nh_part *p) {
    double v = V_NOM * (1.0 + INIT_ERR * nh_stimulus(p, STIM_ACCURACY) +
                        DRIFT_MAX * nh_stimulus(p, STIM_DRIFT) * (nh_ambient(p) - 25.0));
    nh_tune(p, ELEM_REG_VOLTS, v);
    nh_wake_at(p, nh_now(p) + CHECK_EVERY);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        update(p);
}

static void wake(nh_part *p, void *state) {
    (void)state;
    update(p);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    (void)index;
    (void)value;
    update(p);
}

const nh_model ref3425t_model = {
    .name = "ref3425t",
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
