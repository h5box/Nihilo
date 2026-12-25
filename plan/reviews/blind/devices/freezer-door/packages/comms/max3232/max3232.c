/* UMW MAX3232ESE as far as two drivers with their charge pump go.
 *
 * What the pump takes from VCC: a coulomb that V+ delivers costs two of VCC, because the pump
 * doubles, and so does one that flows into V-, because the pump inverts what it has doubled. The
 * load between the two outputs, a capacitance named by the stimulus `load`, takes 2 C (V+ - V-)
 * in every period from both. */
#include "nh_model.h"

#define PUMP_VOLTS 5.5
#define REST_AMPS 1e-3 /* "Supply Current, no load": 1 mA typical, 3 mA at most */

typedef struct {
    nh_time last_rise;
    nh_time shortest; /* period that the current was computed for, 0: none */
    bool on;
} state;

static void output(nh_part *p, int high, int low, bool up) {
    nh_tune(p, high, up ? 1 : 0);
    nh_tune(p, low, up ? 0 : 1);
}

static void drive(nh_part *p) {
    /* Drivers and receivers invert. */
    output(p, ELEM_HIGH1_CLOSED, ELEM_LOW1_CLOSED, !nh_level(p, PIN_DIN1));
    output(p, ELEM_HIGH2_CLOSED, ELEM_LOW2_CLOSED, !nh_level(p, PIN_DIN2));
}

static void power(nh_part *p, void *opaque, bool on) {
    state *s = opaque;
    s->on = on;
    if (!on)
        return;
    nh_tune(p, ELEM_UP_VOLTS, PUMP_VOLTS);
    nh_tune(p, ELEM_DOWN_VOLTS, PUMP_VOLTS);
    nh_drive(p, PIN_ROUT1, nh_level(p, PIN_RIN1) ? NH_LOW : NH_HIGH);
    nh_load(p, PIN_VCC, REST_AMPS);
    drive(p);
}

static void wake(nh_part *p, void *opaque) {
    state *s = opaque;
    s->shortest = 0;
    nh_load(p, PIN_VCC, REST_AMPS);
}

static void edge(nh_part *p, void *opaque, int pin, bool high) {
    state *s = opaque;
    if (pin == PIN_RIN1) {
        nh_drive(p, PIN_ROUT1, high ? NH_LOW : NH_HIGH);
        return;
    }
    drive(p);
    if (pin != PIN_DIN1 || !high)
        return;
    nh_time now = nh_now(p);
    nh_time period = now - s->last_rise;
    s->last_rise = now;
    if (period > 0 && period < 2 * NH_MS) {
        double swing = 2 * 5.4;
        double through = 2 * nh_stimulus(p, STIM_LOAD) * 2 * swing * 1e12 / (double)period;
        if (s->shortest != period) {
            s->shortest = period;
            nh_load(p, PIN_VCC, REST_AMPS + 4 * through);
        }
    }
    nh_wake_at(p, now + 2 * NH_MS);
}

const nh_model max3232 = {
    .name = "max3232",
    .state_size = sizeof(state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
