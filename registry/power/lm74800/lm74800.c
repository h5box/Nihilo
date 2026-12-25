/* TI LM74800-Q1 ideal diode + high-side load switch controller (SNOSD95C Rev C). */
#include "nh_model.h"

#define TICK_FAST (10 * NH_US)
#define TICK_SLOW (100 * NH_US)
#define DGATE_ON_DELAY (2 * NH_US)
#define DGATE_OFF_DELAY (500 * NH_NS) /* Sec. 7.5: 0.5 us fast reverse turn-off */

#define VS_ON 2.85
#define VS_OFF 2.60
#define CAP_GOOD 6.60 /* Sec. 7.5 p. 6: VCAP UVLO rising 6.6 V */
#define CAP_BAD 5.50  /* Sec. 7.5 p. 6: VCAP UVLO falling 5.5 V */
#define EN_SLEEP 0.67 /* Sec. 7.5 p. 5: sleep threshold */
#define EN_ON 1.231
#define EN_OFF 1.131
#define OV_TRIP 1.231
#define OV_CLEAR 1.131
#define FWD_ON 0.0105     /* Sec. 7.5: 10.5 mV regulated forward threshold */
#define REV_OFF (-0.0045) /* Sec. 7.5: -4.5 mV fast reverse turn-off */

#define PUMP_AMPS 460e-6
#define HGATE_UP_AMPS 60e-6
#define IQ_ACTIVE 495e-6
#define IQ_SLEEP 2.87e-6

typedef struct state {
    bool vs_ok;
    bool awake;
    bool en_ok;
    bool ov_tripped;
    bool cap_ok;
    bool d_open;
    bool h_open;
    nh_time d_change;
} state;

static void apply_dgate(nh_part *p, state *s, bool open) {
    s->d_open = open;
    s->d_change = NH_NEVER;
    nh_tune(p, ELEM_D_SHUT_CLOSED, !open);
    nh_tune(p, ELEM_D_OPEN_CLOSED, open);
}

static void apply_hgate(nh_part *p, state *s, bool open) {
    s->h_open = open;
    nh_tune(p, ELEM_H_SHUT_CLOSED, !open);
    nh_tune(p, ELEM_H_OPEN_AMPS, open ? HGATE_UP_AMPS : 0.0);
}

static void update(nh_part *p, state *s) {
    nh_time now = nh_now(p);
    double gnd = nh_volts(p, PIN_GND);
    double vs = nh_volts(p, PIN_VS) - gnd;
    double en = nh_volts(p, PIN_EN_UVLO) - gnd;
    double ov = nh_volts(p, PIN_OV) - gnd;
    double cap = nh_volts(p, PIN_CAP) - nh_volts(p, PIN_VS);
    double vac = nh_volts(p, PIN_A) - nh_volts(p, PIN_C);

    s->vs_ok = vs > (s->vs_ok ? VS_OFF : VS_ON);
    s->awake = s->vs_ok && en > EN_SLEEP;
    s->en_ok = s->awake && en > (s->en_ok ? EN_OFF : EN_ON);
    s->ov_tripped = ov > (s->ov_tripped ? OV_CLEAR : OV_TRIP);
    s->cap_ok = s->awake && cap > (s->cap_ok ? CAP_BAD : CAP_GOOD);

    nh_tune(p, ELEM_CHARGE_AMPS, s->awake ? PUMP_AMPS : 0.0);
    nh_tune(p, ELEM_SELF_AMPS, s->awake ? IQ_ACTIVE : IQ_SLEEP);
    nh_tune(p, ELEM_SW_SNS_CLOSED, s->awake ? 1.0 : 0.0);

    bool want_d = s->cap_ok && (s->d_open ? vac > REV_OFF : vac > FWD_ON);
    if (want_d == s->d_open) {
        s->d_change = NH_NEVER;
    } else if (s->d_change == NH_NEVER) {
        s->d_change = now + (want_d ? DGATE_ON_DELAY : DGATE_OFF_DELAY);
    } else if (s->d_change <= now) {
        apply_dgate(p, s, want_d);
    }

    bool want_h = s->cap_ok && s->en_ok && !s->ov_tripped;
    if (want_h != s->h_open)
        apply_hgate(p, s, want_h);

    nh_time next = now + (s->awake && !s->cap_ok ? TICK_FAST : TICK_SLOW);
    if (s->d_change < next)
        next = s->d_change;
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *st, bool on) {
    state *s = st;
    if (!on)
        return;
    *s = (state){.d_change = NH_NEVER};
    apply_dgate(p, s, false);
    apply_hgate(p, s, false);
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

const nh_model lm74800_model = {
    .name = "lm74800",
    .state_size = sizeof(state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
