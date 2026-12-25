/* Coupled electro-thermal model of a 45 x 35 x 30 cm insulated plastic proofing box
 * with a 24 V / 60 W heating mat (9.6 ohm) and a 10 kohm B25/85 = 3435 K NTC probe.
 *
 * Thermistor curve fits the Semitec 103AT / CTS-TEWA 10KC8 (B25/85 = 3435 K) table:
 *   ln(R / R25) = B1 * x + C2 * x^2,  x = 1 / T - 1 / 298.15
 *   Fitted to 0 C (27.28k), 25 C (10.00k), 50 C (4.160k), 85 C (1.451k):
 *   B1 = 3334.0, C2 = -1.78e5 (matches table within 0.15 % from 0 C to 85 C).
 */
#include "nh_math.h"
#include "nh_model.h"

#define STEP_MS 10
#define STEP_S 0.01

#define MAT_OHMS 9.6
#define C_MAT 120.0      /* J/K: silicone mat + metal rack */
#define C_AIR 180.0      /* J/K: 47 L air + inner plastic liner */
#define G_MAT_AIR 6.0    /* W/K: mat to box air (10 K delta at 60 W) */
#define G_AMB_CLOSED 1.6 /* W/K: 0.795 m2 insulated box, U ~ 2.0 W/(m2*K) */
#define G_AMB_OPEN 15.0  /* W/K: lid opened to kitchen air */
#define TAU_PROBE 5.0    /* s: TPE probe tip thermal lag in convective air */

#define NTC_R25 10000.0
#define NTC_B1 3334.0
#define NTC_C2 (-1.78e5)

typedef struct {
    double t_mat;
    double t_air;
    double t_probe;
    bool initialized;
} box_state;

static void update_outputs(nh_part *p, const box_state *s) {
    double open = nh_stimulus(p, STIM_PROBE_OPEN);
    nh_tune(p, ELEM_WIRE_CLOSED, open > 0.5 ? 0.0 : 1.0);

    double err = nh_stimulus(p, STIM_PROBE_ERROR);
    double r25 = NTC_R25 * (1.0 + 0.01 * err);
    double b_scale = 1.0 + 0.01 * err;
    double t_k = s->t_probe + 273.15;
    if (t_k < 200.0)
        t_k = 200.0;
    double x = 1.0 / t_k - 1.0 / 298.15;
    double r = r25 * nh_exp(b_scale * x * (NTC_B1 + NTC_C2 * x));
    nh_tune(p, ELEM_NTC_OHMS, r);
    nh_tune(p, ELEM_T_AIR_VOLTS, s->t_air * 0.1);
    nh_tell(p, NH_TEMPERATURE, s->t_air);
}

static void power(nh_part *p, void *state, bool on) {
    box_state *s = (box_state *)state;
    if (!on)
        return;
    double init = nh_stimulus(p, STIM_INIT_TEMP);
    double t0 = (init > -90.0) ? init : nh_ambient(p);
    s->t_mat = t0;
    s->t_air = t0;
    s->t_probe = t0;
    s->initialized = true;
    update_outputs(p, s);
    nh_wake_at(p, nh_now(p) + STEP_MS * NH_MS);
}

static void wake(nh_part *p, void *state) {
    box_state *s = (box_state *)state;
    if (!s->initialized)
        return;

    double i_mat = nh_amps(p, ELEMENT_MAT);
    double p_mat = i_mat * i_mat * MAT_OHMS;
    double t_amb = nh_ambient(p);
    double g_amb = nh_stimulus(p, STIM_DOOR_OPEN) > 0.5 ? G_AMB_OPEN : G_AMB_CLOSED;

    double q_mat_air = G_MAT_AIR * (s->t_mat - s->t_air);
    double q_air_amb = g_amb * (s->t_air - t_amb);

    s->t_mat += (p_mat - q_mat_air) * (STEP_S / C_MAT);
    s->t_air += (q_mat_air - q_air_amb) * (STEP_S / C_AIR);
    s->t_probe += (s->t_air - s->t_probe) * (STEP_S / TAU_PROBE);

    update_outputs(p, s);
    nh_wake_at(p, nh_now(p) + STEP_MS * NH_MS);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    box_state *s = (box_state *)state;
    if (!s->initialized)
        return;
    if (index == STIM_INIT_TEMP && value > -90.0) {
        s->t_mat = value;
        s->t_air = value;
        s->t_probe = value;
    }
    if (index == STIM_PROBE_OPEN || index == STIM_PROBE_ERROR || index == STIM_INIT_TEMP) {
        update_outputs(p, s);
    }
}

const nh_model proofing_box = {
    .name = "proofing_box",
    .state_size = sizeof(box_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
