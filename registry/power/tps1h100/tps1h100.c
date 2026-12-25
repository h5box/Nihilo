/* TI TPS1H100B-Q1, SLVSCM2D (December 2019).
 * 40 V 80 mohm typ smart high-side switch (Version B):
 *  - Programmable current limit: Ilim = (VCL,th * KCL) / RCL = 2466 / RCL (CL tied to GND -> 10 A internal limit).
 *  - Analog current sense on CS (when DIAG_EN=1): ICS = Iout / 500 in normal ON state;
 *    pulled up to VCS,H = 4.75 V typ when in current limit or off-state open-load/short-to-battery. */
#include <math.h>

#include "nh_model.h"

#define KCL_VCL_VOLTS 2466.0 /* VCL,th (1.233 V) * KCL (2000), Sec. 7.3.2 Eq. 2 p. 18 */
#define INTERNAL_ILIM_A 10.0
#define MIN_EXT_ILIM_A 0.40
#define SENSE_RATIO_K 500.0 /* K = Iout / ICS = 500 typ, Sec. 7.3.1 Eq. 1 p. 16 */
#define TICK (50 * NH_US)
#define IQ_ON 3.0e-3
#define IQ_OFF_DIAG 1.0e-3
#define IQ_OFF 0.5e-6
#define LIMIT_MARGIN 0.96

typedef struct tps1h100_state {
    bool powered;
    bool cl_faulted;
    double ilim;
} tps1h100_state;

static double read_ilim(nh_part *p, tps1h100_state *s) {
    double v_cl = nh_volts(p, PIN_CL) - nh_volts(p, PIN_GND);
    double i_probe = fmax(nh_amps(p, ELEMENT_PROBE), 1e-9);
    double r_cl = v_cl / i_probe;
    if (r_cl < 50.0)
        return INTERNAL_ILIM_A; /* CL tied to GND -> internal 10 A limit */
    double ilim = KCL_VCL_VOLTS / r_cl;
    if (ilim < MIN_EXT_ILIM_A && !s->cl_faulted && nh_now(p) > 200 * NH_US) {
        s->cl_faulted = true;
        nh_fault(p, "CL resistor %.0f ohm sets %.2f A below the 0.5 A recommended minimum current limit", r_cl, ilim);
    }
    if (ilim > INTERNAL_ILIM_A)
        ilim = INTERNAL_ILIM_A;
    if (ilim < 0.05)
        ilim = 0.05;
    return ilim;
}

static void step(nh_part *p, tps1h100_state *s) {
    if (!s->powered)
        return;

    s->ilim = read_ilim(p, s);
    bool in_on = nh_level(p, PIN_IN);
    bool diag_en = nh_level(p, PIN_DIAG_EN);

    nh_tune(p, ELEM_PASS_LIMIT, s->ilim);
    nh_tune(p, ELEM_ON_VOLTS, in_on ? 3.0 : 0.0);

    double i_out = fmax(nh_amps(p, ELEMENT_PASS), 0.0);
    double v_vs = nh_volts(p, PIN_VS) - nh_volts(p, PIN_GND);
    double v_out = nh_volts(p, PIN_OUT) - nh_volts(p, PIN_GND);

    /* Current-limit fault when output is clamped near Ilim and VOUT drops below VS - 0.5 V;
     * off-state open-load / short-to-battery when VS - VOUT < 1.8 V while IN=0. */
    bool in_limit = in_on && (i_out >= s->ilim * LIMIT_MARGIN) && ((v_vs - v_out) > 0.5);
    bool off_ol = !in_on && ((v_vs - v_out) < 1.8) && (v_vs > 4.0);
    bool fault_high = diag_en && (in_limit || off_ol);

    nh_tune(p, ELEM_CS_FAULT_CLOSED, fault_high ? 1 : 0);
    if (diag_en && in_on && !fault_high) {
        nh_tune(p, ELEM_CS_SENSE_AMPS, i_out / SENSE_RATIO_K);
    } else {
        nh_tune(p, ELEM_CS_SENSE_AMPS, 0.0);
    }

    nh_load(p, PIN_VS, in_on ? IQ_ON : (diag_en ? IQ_OFF_DIAG : IQ_OFF));
    nh_wake_at(p, nh_now(p) + TICK);
}

static void power(nh_part *p, void *state, bool on) {
    tps1h100_state *s = state;
    *s = (tps1h100_state){.powered = on, .ilim = INTERNAL_ILIM_A};
    nh_tune(p, ELEM_ON_VOLTS, 0.0);
    nh_tune(p, ELEM_CS_FAULT_CLOSED, 0);
    nh_tune(p, ELEM_CS_SENSE_AMPS, 0.0);
    if (!on)
        return;
    nh_load(p, PIN_VS, IQ_OFF);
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

const nh_model tps1h100_model = {
    .name = "tps1h100",
    .state_size = sizeof(tps1h100_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
