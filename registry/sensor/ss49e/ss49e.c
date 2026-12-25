/* Honeywell SS49E linear Hall-effect sensor, datasheet 005850-4-EN IL50 (February 2015).
 *
 * Ratiometric sourcing output:
 *   Vout = VS/2 + rest_offset + sensitivity * B_mT, clamped to [0.95 V, VS - 0.95 V] (Table 1 page 3).
 *   Nominal sensitivity: 1.4 mV/Gauss = 14 mV/mT at 5.0 V (2.8 mV/mT per volt of VS, Fig. 3 page 4).
 *   Piece-to-piece spread at 5.0 V: 1.0..1.75 mV/Gauss (gain_error -1..+1), null +/-0.25 V (rest_error -1..+1).
 *   Response time: 3 us typical (Table 1 page 3).
 *
 * Misuse faults caught:
 *   - Supply outside operating range 2.7 V..6.5 V (Table 1 page 3)
 *   - Output sourcing current exceeding 1.5 mA operating limit (Table 1 page 3)
 *   - External pull-up forcing output to sink more than the 65 uA internal pull-down (Fig. 1 page 3)
 *
 * Left out: -0.7% typical nonlinearity, frequency roll-off above 30 kHz, and output noise.
 */
#include "nh_model.h"
#include <math.h>

#define RESPONSE (3 * NH_US)
#define POLL (100 * NH_US)
#define HEADROOM 0.95 /* V from each rail, typical output voltage span (Table 1 page 3) */
#define MAX_SOURCE 1.5e-3
#define MAX_SINK 65e-6

typedef struct ss49e_state {
    bool running;
    bool settled;
    double last_vout;
    bool fault_supply;
    bool fault_source;
    bool fault_sink;
} ss49e_state;

static double clamp(double x, double lo, double hi) {
    return x < lo ? lo : (x > hi ? hi : x);
}

static void update(nh_part *p, ss49e_state *s) {
    if (!s->running)
        return;

    double vs = nh_volts(p, PIN_VS);
    if ((vs < 2.7 || vs > 6.5) && !s->fault_supply) {
        nh_fault(p, "VS = %.2f V is outside the SS49E operating range of 2.7 V to 6.5 V", vs);
        s->fault_supply = true;
    }

    /* Check steady-state output current before any new step change (positive = sourcing, negative = sinking).
     * nh_amps on a supply element uses passive sign convention (positive entering OUT), so negate it. */
    if (s->settled) {
        double i_out = -nh_amps(p, ELEMENT_LEVEL);
        if (i_out > MAX_SOURCE * 1.05 && !s->fault_source) {
            nh_fault(p, "OUT sources %.2f mA, above the 1.5 mA maximum operating current of the SS49E", i_out * 1e3);
            s->fault_source = true;
        } else if (i_out < -MAX_SINK * 2.0 && !s->fault_sink) {
            nh_fault(p,
                     "OUT is pulled up to sink %.0f uA; SS49E is a sourcing output with only 65 uA internal pull-down",
                     -i_out * 1e6);
            s->fault_sink = true;
        }
    }

    /* Supply current scales mildly with VS (Fig. 3 page 4): ~4.5 mA at 3 V, ~6 mA at 5 V, ~7 mA at 6.5 V. */
    double iq = 6.0e-3 * (0.4 + 0.6 * clamp(vs, 2.7, 6.5) / 5.0);
    nh_load(p, PIN_VS, iq);

    double field_mt = nh_stimulus(p, STIM_FIELD);
    double temp_c = nh_stimulus(p, STIM_TEMPERATURE);
    double gain_err = clamp(nh_stimulus(p, STIM_GAIN_ERROR), -1.0, 1.0);
    double rest_err = clamp(nh_stimulus(p, STIM_REST_ERROR), -1.0, 1.0);

    /* Sensitivity at 5 V: 14 mV/mT typ, 10 mV/mT min (gain_err=-1), 17.5 mV/mT max (gain_err=+1). */
    double sense_5v = gain_err >= 0.0 ? (14.0e-3 + 3.5e-3 * gain_err) : (14.0e-3 + 4.0e-3 * gain_err);
    double sense = sense_5v * (vs / 5.0);

    /* Typical temperature drift stays near 0 at 25 C; apply modest mid-band slope from Fig. 3 page 4. */
    double dt = temp_c - 25.0;
    double temp_factor = dt >= 0.0 ? (1.0 - 0.0005 * dt) : (1.0 + 0.0007 * dt);
    sense *= temp_factor;

    double v_null = 0.5 * vs + rest_err * 0.25 * (vs / 5.0);
    double lo = fmin(HEADROOM, 0.5 * vs);
    double hi = fmax(vs - HEADROOM, 0.5 * vs);
    double v_out = clamp(v_null + sense * field_mt, lo, hi);
    if (fabs(v_out - s->last_vout) > 1e-4) {
        s->last_vout = v_out;
        s->settled = false;
        nh_tune(p, ELEM_LEVEL_VOLTS, v_out);
    } else {
        s->settled = true;
    }

    nh_wake_at(p, nh_now(p) + POLL);
}

static void power(nh_part *p, void *state, bool on) {
    ss49e_state *s = state;
    s->running = on;
    s->settled = false;
    s->last_vout = -1.0;
    if (!on) {
        nh_tune(p, ELEM_LEVEL_VOLTS, 0.0);
        return;
    }
    s->fault_supply = false;
    s->fault_source = false;
    s->fault_sink = false;
    update(p, s);
}

static void wake(nh_part *p, void *state) {
    update(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    ss49e_state *s = state;
    (void)index;
    (void)value;
    if (s->running)
        nh_wake_at(p, nh_now(p) + RESPONSE);
}

const nh_model ss49e_model = {
    .name = "ss49e",
    .state_size = sizeof(ss49e_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
