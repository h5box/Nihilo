/* TI LM5106, SNVS424D (December 2014).
 * 100 V half-bridge gate driver with single PWM input (IN), active-high enable (EN),
 * resistor-programmable dead-time on RDT (3 V bias, 86 ns at 10 kohm to 510 ns at 100 kohm),
 * VDD UVLO (6.9 V / 6.4 V), and HB-HS UVLO (6.6 V / 6.2 V). */
#include <math.h>

#include "nh_model.h"

#define OFF_DELAY_NS 32.0
#define HB_UVLO_ON 6.6
#define HB_UVLO_OFF 6.2
#define HB_MAX_VOLTS 18.0
#define IDD_QUIESCENT 340e-6
#define RDT_BIAS_VOLTS 3.0
#define RDT_SRC_OHMS 2000.0
#define NEXT_LOOK (50 * NH_US)

typedef struct output_state {
    bool asked;
    bool is;
    bool weak;
    nh_time due;
    nh_time fell;
} output_state;

typedef struct lm5106_state {
    output_state out[2]; /* 0: HO (follows IN & EN), 1: LO (follows !IN & EN) */
    bool powered;
    bool rdt_faulted;
    bool hb_faulted;
    double dead_ns;
} lm5106_state;

static nh_time ns(double v) {
    return (nh_time)(v * (double)NH_NS);
}

static void drive_side(nh_part *p, int side, bool high) {
    if (side == 0) {
        nh_tune(p, ELEM_H_UP_CLOSED, high);
        nh_tune(p, ELEM_H_DOWN_CLOSED, !high);
    } else {
        nh_tune(p, ELEM_L_UP_CLOSED, high);
        nh_tune(p, ELEM_L_DOWN_CLOSED, !high);
    }
}

/* Linear fit to EC table p. 6 (10 kohm -> 86 ns, 100 kohm -> 510 ns): DT = 39 + 4.71 * R_kohm.
 * Grounding RDT (< 100 ohm) selects minimum dead-time (Section 7.1 p. 11). */
static double measure_dead_ns(nh_part *p, lm5106_state *s) {
    double v = nh_volts(p, PIN_RDT) - nh_volts(p, PIN_VSS);
    if (v <= 0.14)
        return 39.0; /* RDT grounded (< ~100 ohm): minimum dead-time */
    double r_ohms = (v < RDT_BIAS_VOLTS - 0.03) ? (RDT_SRC_OHMS * v / (RDT_BIAS_VOLTS - v)) : 1e9;
    double r_kohm = r_ohms * 1e-3;
    if ((r_kohm < 4.5 || r_kohm > 160.0) && !s->rdt_faulted && nh_now(p) > 200 * NH_US) {
        s->rdt_faulted = true;
        nh_fault(p, "RDT resistance %.1f kohm is outside the datasheet range (grounded or 5 to 100 kohm)", r_kohm);
    }
    if (r_kohm > 160.0)
        r_kohm = 160.0;
    return 39.0 + 4.71 * r_kohm;
}

static void step(nh_part *p, lm5106_state *s) {
    nh_time now = nh_now(p);
    nh_time next = NH_NEVER;
    if (!s->powered)
        return;

    s->dead_ns = measure_dead_ns(p, s);
    double floating = nh_volts(p, PIN_HB) - nh_volts(p, PIN_HS);
    if (floating > HB_MAX_VOLTS * 1.02 && !s->hb_faulted) {
        s->hb_faulted = true;
        nh_fault(p, "%.1f V between HB and HS exceeds the %.0f V absolute maximum", floating, HB_MAX_VOLTS);
    }

    bool en = nh_level(p, PIN_EN);
    bool in = nh_level(p, PIN_IN);
    bool want[2] = {en && in, en && !in};

    for (int side = 0; side < 2; side++) {
        output_state *o = &s->out[side];
        if (o->asked != want[side]) {
            o->asked = want[side];
            o->weak = false;
            o->due = now + ns(o->asked ? (OFF_DELAY_NS + s->dead_ns) : OFF_DELAY_NS);
        }
    }

    /* Turn off first so the opposite side enforces full dead-time after fall. */
    for (int side = 0; side < 2; side++) {
        output_state *o = &s->out[side];
        if (o->is && !o->asked) {
            if (now >= o->due) {
                o->is = false;
                o->fell = now;
                drive_side(p, side, false);
            } else if (o->due < next) {
                next = o->due;
            }
        }
    }

    for (int side = 0; side < 2; side++) {
        output_state *o = &s->out[side];
        output_state *other = &s->out[!side];
        if (!o->is && o->asked && !o->weak) {
            nh_time from = o->due;
            if (other->is && other->due > from)
                from = other->due;
            if (other->fell && other->fell + ns(s->dead_ns) > from)
                from = other->fell + ns(s->dead_ns);
            if (now < from || other->is) {
                if (from < next)
                    next = from;
            } else if (side == 0 && floating < HB_UVLO_ON) {
                o->weak = true;
            } else {
                o->is = true;
                drive_side(p, side, true);
            }
        }
        if (side == 0 && o->is) {
            if (floating < HB_UVLO_OFF) {
                o->is = false;
                o->weak = true;
                o->fell = now;
                drive_side(p, 0, false);
            } else if (now + NEXT_LOOK < next) {
                next = now + NEXT_LOOK;
            }
        }
    }

    if (!s->rdt_faulted && now < 250 * NH_US && 250 * NH_US < next)
        next = 250 * NH_US;
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    lm5106_state *s = state;
    *s = (lm5106_state){.powered = on, .dead_ns = 86.0};
    drive_side(p, 0, false);
    drive_side(p, 1, false);
    if (!on)
        return;
    nh_load(p, PIN_VDD, IDD_QUIESCENT);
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

const nh_model lm5106_model = {
    .name = "lm5106",
    .state_size = sizeof(lm5106_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
