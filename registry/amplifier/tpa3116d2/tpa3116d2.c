/* TI TPA3116D2 stereo Class-D BTL audio amplifier behavioral model (SLOS708G Rev G).
 *
 * Models averaged stereo BTL outputs updated every 16 us (62.5 kHz rate), GAIN/SLV divider decode
 * (Table 1 p. 14: 20/26/32/36 dB), SDZ shutdown, MUTE fast Hi-Z, > 7.5 A overcurrent protection,
 * > 150 C thermal shutdown (RthetaJA = 14 C/W with EVM heatsink), and open-drain FAULTZ reporting. */
#include "nh_model.h"

#include <math.h>

#define EACH (16 * NH_US)
#define RETRY (10 * NH_MS)
#define IQ_ACTIVE 32e-3 /* Sec. 6.5 p. 6: 32 mA typ at 24 V */
#define IQ_SHUTDOWN 50e-6
#define SWITCHING 1.04 /* ~90% efficiency including switching loss (estimate) */
#define RDS_LEG 0.13   /* 120 mohm rDS(on) + 10 mohm switch */
#define OCP_AMPS 7.5   /* Sec. 6.5: 7.5 A typ short-circuit current limit */
#define THETA_JA 14.0  /* Sec. 6.4 p. 6: with EVM heatsink */
#define THERMAL_TRIP 150.0
#define THERMAL_CLEAR 125.0
#define WARMS_IN 0.25 /* s (estimate for heatsinked package) */
#define UNHEARD 1e-3  /* V */

typedef struct {
    double gain;
    double mid;
    double half_l, half_r;
    double warmer;
    nh_time felt;
    bool on;
    bool faulted;
} tpa_state;

/* Decodes GAIN/SLV divider ratio against GVDD per Table 1 p. 14 (20/26/32/36 dB). */
static double decode_gain(nh_part *p) {
    double gvdd = nh_volts(p, PIN_GVDD);
    if (gvdd < 2.0)
        return 10.0;
    double ratio = nh_volts(p, PIN_GAIN_SLV) / gvdd;
    /* Master ratios: 0.00 (20 dB), 0.167 (26 dB), 0.281 (32 dB), 0.385 (36 dB);
     * Slave ratios:  0.500 (20 dB), 0.615 (26 dB), 0.719 (32 dB), 0.862 (36 dB). */
    if (ratio < 0.10 || (ratio >= 0.44 && ratio < 0.56))
        return 10.0; /* 20 dB */
    if (ratio < 0.22 || (ratio >= 0.56 && ratio < 0.67))
        return 20.0; /* 26 dB */
    if (ratio < 0.33 || (ratio >= 0.67 && ratio < 0.79))
        return 39.81; /* 32 dB */
    return 63.10;     /* 36 dB */
}

static double junction_c(nh_part *p, tpa_state *s, double watts) {
    double dt = (double)(nh_now(p) - s->felt) / (double)NH_S;
    double end = watts * THETA_JA;
    s->warmer = end + (s->warmer - end) * exp(-dt / WARMS_IN);
    s->felt = nh_now(p);
    return nh_ambient(p) + s->warmer;
}

static void set_outputs(nh_part *p, tpa_state *s, bool active) {
    s->on = active;
    double en = active ? 1.0 : 0.0;
    nh_tune(p, ELEM_EN_PL_CLOSED, en);
    nh_tune(p, ELEM_EN_NL_CLOSED, en);
    nh_tune(p, ELEM_EN_PR_CLOSED, en);
    nh_tune(p, ELEM_EN_NR_CLOSED, en);
    nh_drive(p, PIN_FAULTZ, s->faulted ? NH_LOW : NH_Z);
    if (!active) {
        bool sdz = nh_level(p, PIN_SDZ);
        nh_load(p, PIN_PVCC, sdz ? IQ_ACTIVE * 0.5 : IQ_SHUTDOWN);
    }
    nh_wake_at(p, active ? nh_now(p) + EACH : (s->faulted ? nh_now(p) + RETRY : NH_NEVER));
}

static bool want_active(nh_part *p, const tpa_state *s) {
    return nh_level(p, PIN_SDZ) && !nh_level(p, PIN_MUTE) && !s->faulted;
}

static void follow(nh_part *p, tpa_state *s) {
    double pvcc = fmax(nh_volts(p, PIN_PVCC), 0.0);
    double mid = pvcc * 0.5;

    double ipl = nh_amps(p, ELEMENT_EN_PL);
    double inl = nh_amps(p, ELEMENT_EN_NL);
    double ipr = nh_amps(p, ELEMENT_EN_PR);
    double inr = nh_amps(p, ELEMENT_EN_NR);

    if (fabs(ipl) > OCP_AMPS || fabs(inl) > OCP_AMPS || fabs(ipr) > OCP_AMPS || fabs(inr) > OCP_AMPS) {
        nh_note(p, "TPA3116D2 output current exceeded %.1f A: FAULTZ asserted", OCP_AMPS);
        s->faulted = true;
        set_outputs(p, s, false);
        return;
    }

    double p_out =
        (mid + s->half_l) * ipl + (mid - s->half_l) * inl + (mid + s->half_r) * ipr + (mid - s->half_r) * inr;
    double p_loss = RDS_LEG * (ipl * ipl + inl * inl + ipr * ipr + inr * inr) + (SWITCHING - 1.0) * fmax(p_out, 0.0) +
                    IQ_ACTIVE * pvcc;
    if (junction_c(p, s, p_loss) > THERMAL_TRIP) {
        nh_note(p, "TPA3116D2 junction exceeded %.0f C: thermal shutdown", THERMAL_TRIP);
        s->faulted = true;
        set_outputs(p, s, false);
        return;
    }

    double v_l = nh_volts(p, PIN_LINP) - nh_volts(p, PIN_LINN);
    double v_r = nh_volts(p, PIN_RINP) - nh_volts(p, PIN_RINN);
    double half_l = 0.5 * s->gain * v_l;
    double half_r = 0.5 * s->gain * v_r;
    if (half_l > mid)
        half_l = mid;
    else if (half_l < -mid)
        half_l = -mid;
    if (half_r > mid)
        half_r = mid;
    else if (half_r < -mid)
        half_r = -mid;

    if (fabs(mid - s->mid) + fabs(half_l - s->half_l) > UNHEARD) {
        nh_tune(p, ELEM_DRV_PL_VOLTS, mid + half_l);
        nh_tune(p, ELEM_DRV_NL_VOLTS, mid - half_l);
        s->half_l = half_l;
    }
    if (fabs(mid - s->mid) + fabs(half_r - s->half_r) > UNHEARD) {
        nh_tune(p, ELEM_DRV_PR_VOLTS, mid + half_r);
        nh_tune(p, ELEM_DRV_NR_VOLTS, mid - half_r);
        s->half_r = half_r;
    }
    s->mid = mid;

    double load_a = pvcc > 0.5 ? fmax(p_out, 0.0) / pvcc * SWITCHING : 0.0;
    nh_load(p, PIN_PVCC, IQ_ACTIVE + load_a);
}

static void power(nh_part *p, void *st, bool on) {
    tpa_state *s = st;
    if (!on) {
        nh_drive(p, PIN_FAULTZ, NH_Z);
        return;
    }
    *s = (tpa_state){.gain = 10.0, .felt = nh_now(p)};
    double mid = fmax(nh_volts(p, PIN_PVCC), 0.0) * 0.5;
    s->mid = mid;
    nh_tune(p, ELEM_DRV_PL_VOLTS, mid);
    nh_tune(p, ELEM_DRV_NL_VOLTS, mid);
    nh_tune(p, ELEM_DRV_PR_VOLTS, mid);
    nh_tune(p, ELEM_DRV_NR_VOLTS, mid);
    s->gain = decode_gain(p);
    set_outputs(p, s, want_active(p, s));
}

static void wake(nh_part *p, void *st) {
    tpa_state *s = st;
    if (s->on) {
        follow(p, s);
        if (s->on)
            nh_wake_at(p, nh_now(p) + EACH);
    } else if (s->faulted) {
        if (junction_c(p, s, 0.0) > THERMAL_CLEAR) {
            nh_wake_at(p, nh_now(p) + RETRY);
        } else {
            s->faulted = false;
            s->gain = decode_gain(p);
            set_outputs(p, s, want_active(p, s));
        }
    }
}

static void edge(nh_part *p, void *st, int pin, bool high) {
    tpa_state *s = st;
    (void)high;
    if (pin != PIN_SDZ && pin != PIN_MUTE)
        return;
    junction_c(p, s, 0.0);
    if (pin == PIN_SDZ && !nh_level(p, PIN_SDZ))
        s->faulted = false;
    bool want = want_active(p, s);
    if (want != s->on) {
        if (want)
            s->gain = decode_gain(p);
        set_outputs(p, s, want);
    }
}

const nh_model tpa3116d2 = {
    .name = "tpa3116d2",
    .state_size = sizeof(tpa_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
