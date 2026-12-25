/* TI LM5060 high-side protection controller (SNVS628H Rev H). */
#include "nh_model.h"

#define TICK (25 * NH_US)
#define TIMER_LATCH 2.0
#define TIMER_STARTUP_AMPS 6e-6 /* Sec. 6.5: 6 uA while VGS < 5 V */
#define TIMER_FAULT_AMPS 11e-6  /* Sec. 6.5: 11 uA while VGS >= 5 V */
#define TIMER_DISCHARGE_AMPS 2e-3
#define GATE_UP_AMPS 24e-6
#define GATE_DN_NORM 2.2e-3
#define GATE_DN_FAST 80e-3
#define IQ_ACTIVE 1.7e-3
#define IQ_SHUTDOWN 15e-6

#define OVP_RISE 2.0
#define OVP_FALL 1.76

typedef struct state {
    bool latched;
    bool ovp_tripped;
    bool prev_allow;
} state;

static void update(nh_part *p, state *s) {
    bool en = nh_level(p, PIN_EN);
    bool uvlo = nh_level(p, PIN_UVLO);
    double v_ovp = nh_volts(p, PIN_OVP);
    if (!s->ovp_tripped && v_ovp >= OVP_RISE)
        s->ovp_tripped = true;
    else if (s->ovp_tripped && v_ovp <= OVP_FALL)
        s->ovp_tripped = false;
    bool ovp = s->ovp_tripped;
    bool allow = en && uvlo;

    /* Toggling EN or UVLO low resets the VDS fault latch (Sec. 5 p. 3). */
    if (!allow)
        s->latched = false;

    double sense = nh_volts(p, PIN_SENSE);
    double out = nh_volts(p, PIN_OUT);
    double gate = nh_volts(p, PIN_GATE);
    double timer = nh_volts(p, PIN_TIMER);
    bool vds_fault = out < sense;
    bool vgs_high = (gate - out) >= 5.0;

    bool active = allow && !ovp && !s->latched;
    if (active && vds_fault) {
        nh_tune(p, ELEM_TIMER_UP_AMPS, vgs_high ? TIMER_FAULT_AMPS : TIMER_STARTUP_AMPS);
        nh_tune(p, ELEM_TIMER_DN_AMPS, 0.0);
        if (timer >= TIMER_LATCH) {
            s->latched = true;
            active = false;
            nh_note(p, "LM5060 VDS fault timer reached 2.0 V: GATE latched off");
        }
    } else {
        nh_tune(p, ELEM_TIMER_UP_AMPS, 0.0);
        nh_tune(p, ELEM_TIMER_DN_AMPS, TIMER_DISCHARGE_AMPS);
    }

    nh_tune(p, ELEM_GATE_UP_AMPS, active ? GATE_UP_AMPS : 0.0);
    nh_tune(p, ELEM_GATE_DN_AMPS, active ? 0.0 : ((ovp || s->latched) ? GATE_DN_FAST : GATE_DN_NORM));
    nh_tune(p, ELEM_SELF_AMPS, en ? IQ_ACTIVE : IQ_SHUTDOWN);

    /* nPGD is active-low when enabled, not latched, and VOUT > VSENSE (Sec. 5 p. 3). */
    bool pg_ok = active && !vds_fault;
    nh_drive(p, PIN_NPGD, pg_ok ? NH_LOW : NH_Z);

    s->prev_allow = allow;
    nh_wake_at(p, nh_now(p) + TICK);
}

static void power(nh_part *p, void *st, bool on) {
    state *s = st;
    if (!on)
        return;
    *s = (state){0};
    update(p, s);
}

static void wake(nh_part *p, void *st) {
    update(p, st);
}

static void edge(nh_part *p, void *st, int pin, bool high) {
    (void)pin;
    (void)high;
    update(p, st);
}

const nh_model lm5060_model = {
    .name = "lm5060",
    .state_size = sizeof(state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
