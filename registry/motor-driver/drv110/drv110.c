/* TI DRV110, SLVSBA8G (March 2018).
 * Peak-and-hold PWM solenoid/brake current controller:
 *  - EN defaults HIGH via internal divider (pulled HIGH on power-up).
 *  - STATUS is open-drain active-LOW OK (low when powered and EN=1; Hi-Z otherwise).
 *  - KEEP capacitor charges at 1 uA to 100 mV (tKEEP = CKEEP * 1e5 s/F), then transitions from VPEAK to VHOLD.
 *  - Cycle-by-cycle current control: OUT turns high at PWMCLK rising edge (min duty 7.5%), turns off when VSENSE >=
 * VREF. */
#include <math.h>

#include "nh_model.h"

#define PROBE_OHMS 100e3
#define KEEP_THRESH_V 0.100
#define DMIN_FRAC 0.075
#define IQ_ACTIVE 360e-6
#define IQ_STANDBY 200e-6
#define SUBSTEPS 16

typedef struct drv110_state {
    bool powered;
    bool enabled;
    bool in_peak;
    bool out_on;
    bool cfg_faulted;
    double v_peak;
    double v_hold;
    nh_time period;
    nh_time cycle_start;
    nh_time next_sample;
} drv110_state;

static double probe_ohms(nh_part *p, int pin) {
    double v = nh_volts(p, pin) - nh_volts(p, PIN_GND);
    if (v <= 0.005)
        return 0.0; /* tied to GND */
    if (v >= 0.995)
        return 1e9; /* open */
    return PROBE_OHMS * v / (1.0 - v);
}

static void read_config(nh_part *p, drv110_state *s) {
    double r_peak = probe_ohms(p, PIN_PEAK);
    double r_hold = probe_ohms(p, PIN_HOLD);
    double r_osc = probe_ohms(p, PIN_OSC);

    /* PEAK (Sec. 7.3.3 Eq. 2 & Fig. 4 pp. 10-11): GND -> 300 mV; 55..66.67k -> 900 mV; 66.67k..2M -> 60k/R. */
    if (r_peak < 1000.0) {
        s->v_peak = 0.300;
    } else if (r_peak >= 55e3 && r_peak <= 66.67e3) {
        s->v_peak = 0.900;
    } else if (r_peak > 66.67e3 && r_peak <= 2.1e6) {
        s->v_peak = 60e3 / r_peak;
    } else {
        s->v_peak = 0.300;
        if (!s->cfg_faulted && nh_now(p) > 200 * NH_US) {
            s->cfg_faulted = true;
            nh_fault(p, "PEAK resistor %.0f ohm is outside DRV110 allowed range (GND or 66.7 kohm to 2 Mohm)", r_peak);
        }
    }

    /* HOLD (Sec. 7.3.3 Eq. 3 & Fig. 4 pp. 10-11): GND -> 50 mV; 55..66.67k -> 150 mV; 66.67k..333k -> 10k/R. */
    if (r_hold < 1000.0) {
        s->v_hold = 0.050;
    } else if (r_hold >= 55e3 && r_hold <= 66.67e3) {
        s->v_hold = 0.150;
    } else if (r_hold > 66.67e3 && r_hold <= 350e3) {
        s->v_hold = 10e3 / r_hold;
    } else {
        s->v_hold = 0.050;
        if (!s->cfg_faulted && nh_now(p) > 200 * NH_US) {
            s->cfg_faulted = true;
            nh_fault(p, "HOLD resistor %.0f ohm is outside DRV110 allowed range (GND or 66.7 kohm to 333 kohm)",
                     r_hold);
        }
    }

    /* OSC (Sec. 7.3.4 Eq. 4 p. 11): GND -> 20 kHz; 160k..2M -> 4000 kHz*kohm / ROSC. */
    double f_hz = 20000.0;
    if (r_osc < 1000.0) {
        f_hz = 20000.0;
    } else if (r_osc >= 150e3 && r_osc <= 2.1e6) {
        f_hz = 4e9 / r_osc;
    } else {
        if (!s->cfg_faulted && nh_now(p) > 200 * NH_US) {
            s->cfg_faulted = true;
            nh_fault(p, "OSC resistor %.0f ohm is outside DRV110 allowed range (GND or 160 kohm to 2 Mohm)", r_osc);
        }
    }
    s->period = (nh_time)(1e12 / f_hz);
}

static void set_out(nh_part *p, drv110_state *s, bool on) {
    if (s->out_on == on)
        return;
    s->out_on = on;
    nh_tune(p, ELEM_OUT_HI_CLOSED, on);
    nh_tune(p, ELEM_OUT_LO_CLOSED, !on);
}

static void step(nh_part *p, drv110_state *s) {
    nh_time now = nh_now(p);
    if (!s->powered)
        return;

    read_config(p, s);
    bool en = nh_level(p, PIN_EN);
    if (!en) {
        s->enabled = false;
        s->in_peak = false;
        set_out(p, s, false);
        nh_tune(p, ELEM_STAT_CLOSED, 0);
        nh_tune(p, ELEM_KEEP_DIS_CLOSED, 1);
        nh_load(p, PIN_VIN, IQ_STANDBY);
        nh_wake_at(p, (!s->cfg_faulted && now < 250 * NH_US) ? (250 * NH_US) : NH_NEVER);
        return;
    }

    if (!s->enabled) {
        s->enabled = true;
        s->in_peak = true;
        s->cycle_start = now;
        nh_tune(p, ELEM_STAT_CLOSED, 1);
        nh_tune(p, ELEM_KEEP_DIS_CLOSED, 0);
        nh_load(p, PIN_VIN, IQ_ACTIVE);
        set_out(p, s, true);
    }

    /* Check KEEP comparator (100 mV threshold terminates peak phase and discharges CKEEP). */
    if (s->in_peak) {
        double v_keep = nh_volts(p, PIN_KEEP) - nh_volts(p, PIN_GND);
        if (v_keep >= KEEP_THRESH_V) {
            s->in_peak = false;
            nh_tune(p, ELEM_KEEP_DIS_CLOSED, 1);
        }
    }

    /* Advance PWM cycle if period elapsed. */
    if (now >= s->cycle_start + s->period) {
        nh_time elapsed = now - s->cycle_start;
        s->cycle_start += (elapsed / s->period) * s->period;
        set_out(p, s, true);
    }

    /* Cycle-by-cycle peak current cutoff after minimum on-time DMIN (7.5% of period). */
    nh_time min_on = (nh_time)((double)s->period * DMIN_FRAC);
    double v_ref = s->in_peak ? s->v_peak : s->v_hold;
    double v_sense = nh_volts(p, PIN_SENSE) - nh_volts(p, PIN_GND);
    if (s->out_on && (now >= s->cycle_start + min_on) && (v_sense >= v_ref)) {
        set_out(p, s, false);
    }

    nh_time next_cycle = s->cycle_start + s->period;
    nh_time next = next_cycle;
    if (s->out_on) {
        nh_time min_end = s->cycle_start + min_on;
        nh_time sample = (now < min_end) ? min_end : (now + 2 * NH_US);
        if (sample < next)
            next = sample;
    } else if (s->in_peak) {
        if (now + 10 * NH_US < next)
            next = now + 10 * NH_US;
    }
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    drv110_state *s = state;
    *s = (drv110_state){.powered = on, .v_peak = 0.3, .v_hold = 0.05, .period = 50 * NH_US};
    nh_tune(p, ELEM_OUT_HI_CLOSED, 0);
    nh_tune(p, ELEM_OUT_LO_CLOSED, 1);
    nh_tune(p, ELEM_STAT_CLOSED, 0);
    nh_tune(p, ELEM_KEEP_DIS_CLOSED, 1);
    if (!on)
        return;
    /* Internal resistor divider pulls floating EN HIGH (p. 6, Fig. 7.2 p. 8). */
    nh_pull(p, PIN_EN, NH_HIGH);
    nh_load(p, PIN_VIN, IQ_STANDBY);
    step(p, s);
}

static void wake(nh_part *p, void *state) {
    step(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin;
    (void)high;
    step(p, state);
}

const nh_model drv110_model = {
    .name = "drv110",
    .state_size = sizeof(drv110_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
