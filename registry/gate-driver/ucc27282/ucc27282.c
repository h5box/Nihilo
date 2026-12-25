/* TI UCC27282, SNVSAQ5B (May 2022).
 * 100 V 3 A half-bridge gate driver with independent HI/LI inputs, hardware cross-conduction
 * interlock (both inputs high force both outputs low), active-high EN with internal pulldown,
 * VDD UVLO (5.0 V / 4.5 V) and HB-HS UVLO (3.7 V / 3.3 V). */
#include "nh_model.h"

#define PROP_DELAY_NS 16.0
#define TEN_US 18.0
#define TDIS_US 1.5
#define HB_UVLO_ON 3.7
#define HB_UVLO_OFF 3.3
#define HB_MAX_VOLTS 20.0
#define IDD_ENABLED 300e-6
#define IDD_DISABLED 7e-6
#define NEXT_LOOK (50 * NH_US)

typedef struct output_state {
    bool asked;
    bool is;
    bool weak;
    nh_time due;
} output_state;

typedef struct ucc27282_state {
    output_state out[2]; /* 0: high-side (HO), 1: low-side (LO) */
    bool powered;
    bool en_asked;
    bool en_active;
    nh_time en_due;
    bool hb_faulted;
} ucc27282_state;

static void drive_side(nh_part *p, int side, bool high) {
    if (side == 0) {
        nh_tune(p, ELEM_H_UP_CLOSED, high);
        nh_tune(p, ELEM_H_DOWN_CLOSED, !high);
    } else {
        nh_tune(p, ELEM_L_UP_CLOSED, high);
        nh_tune(p, ELEM_L_DOWN_CLOSED, !high);
    }
}

static void step(nh_part *p, ucc27282_state *s) {
    nh_time now = nh_now(p);
    nh_time next = NH_NEVER;
    if (!s->powered)
        return;

    bool en_pin = nh_level(p, PIN_EN);
    if (en_pin != s->en_asked) {
        s->en_asked = en_pin;
        s->en_due = now + (nh_time)((en_pin ? TEN_US : TDIS_US) * (double)NH_US);
    }
    if (s->en_active != s->en_asked) {
        if (now >= s->en_due) {
            s->en_active = s->en_asked;
            nh_load(p, PIN_VDD, s->en_active ? IDD_ENABLED : IDD_DISABLED);
        } else if (s->en_due < next) {
            next = s->en_due;
        }
    }

    double floating = nh_volts(p, PIN_HB) - nh_volts(p, PIN_HS);
    if (floating > HB_MAX_VOLTS * 1.02 && !s->hb_faulted) {
        s->hb_faulted = true;
        nh_fault(p, "%.1f V between HB and HS exceeds the %.0f V absolute maximum", floating, HB_MAX_VOLTS);
    }

    bool hi = nh_level(p, PIN_HI);
    bool li = nh_level(p, PIN_LI);
    /* Cross-conduction interlock: HI=1 and LI=1 simultaneously force both HO and LO low (p. 14). */
    bool want[2] = {false, false};
    if (s->en_active && !(hi && li)) {
        want[0] = hi;
        want[1] = li;
    }

    for (int side = 0; side < 2; side++) {
        output_state *o = &s->out[side];
        if (o->asked != want[side]) {
            o->asked = want[side];
            o->weak = false;
            o->due = now + (nh_time)(PROP_DELAY_NS * (double)NH_NS);
        }
    }

    /* Turn off before turning on so transitions never overlap in a single event step. */
    for (int side = 0; side < 2; side++) {
        output_state *o = &s->out[side];
        if (o->is && !o->asked) {
            if (now >= o->due) {
                o->is = false;
                drive_side(p, side, false);
            } else if (o->due < next) {
                next = o->due;
            }
        }
    }

    for (int side = 0; side < 2; side++) {
        output_state *o = &s->out[side];
        if (!o->is && o->asked && !o->weak) {
            if (now < o->due) {
                if (o->due < next)
                    next = o->due;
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
                drive_side(p, 0, false);
            } else if (now + NEXT_LOOK < next) {
                next = now + NEXT_LOOK;
            }
        }
    }

    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    ucc27282_state *s = state;
    *s = (ucc27282_state){.powered = on};
    drive_side(p, 0, false);
    drive_side(p, 1, false);
    if (!on)
        return;
    bool en_pin = nh_level(p, PIN_EN);
    s->en_asked = en_pin;
    s->en_active = en_pin;
    nh_load(p, PIN_VDD, en_pin ? IDD_ENABLED : IDD_DISABLED);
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

const nh_model ucc27282_model = {
    .name = "ucc27282",
    .state_size = sizeof(ucc27282_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
