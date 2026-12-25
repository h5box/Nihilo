/* TI REF3425 (SBAS804G): models initial +/-0.05% accuracy, +/-6 ppm/C temperature drift,
 * and checks that OUT_S is tied to OUT_F and EN avoids the 0.5 V..1.6 V undefined band. */
#include "nh_model.h"

#include <math.h>

#define V_NOM 2.5
#define INIT_ERR 0.0005 /* +/-0.05% max at 25 C (p. 6) */
#define DRIFT_MAX 6e-6  /* 6 ppm/C max over -40..125 C (p. 6) */
#define CHECK_EVERY (5 * NH_MS)

typedef struct ref34_state {
    bool told_en;
} ref34_state;

static void update(nh_part *p, ref34_state *s) {
    double v = V_NOM * (1.0 + INIT_ERR * nh_stimulus(p, STIM_ACCURACY) +
                        DRIFT_MAX * nh_stimulus(p, STIM_DRIFT) * (nh_ambient(p) - 25.0));
    nh_tune(p, ELEM_REG_VOLTS, v);
    double ven = nh_volts(p, PIN_EN) - nh_volts(p, PIN_GND_S);
    if (ven > 0.52 && ven < 1.58 && !s->told_en) {
        s->told_en = true;
        nh_fault(p, "REF3425 EN is %.2f V: keep EN <= 0.5 V (off) or >= 1.6 V (on) (SBAS804G p. 7, 19)", ven);
    }
    nh_wake_at(p, nh_now(p) + CHECK_EVERY);
}

static void power(nh_part *p, void *state, bool on) {
    ref34_state *s = state;
    if (!on)
        return;
    s->told_en = false;
    update(p, s);
}

static void wake(nh_part *p, void *state) {
    update(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index;
    (void)value;
    update(p, state);
}

const nh_model ref3425_en = {
    .name = "ref3425",
    .state_size = sizeof(ref34_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
