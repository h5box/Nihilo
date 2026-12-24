/* RS-232 transceivers of the SP3232 kind: two drivers and two receivers, all of them upside down.
 *
 * Bits pass one by one, as levels in the circuit. The charge pump is two sources that come up once its capacitors are found: at power-up the
 * model lifts C1P and C2P, and a capacitor takes C1N and C2N along, which 10 kohm then pull down. How far
 * they are after WAIT says how large it is.
 *
 * What VP and VN give is taken twice from VCC, for that is what a pump that doubles does.
 *
 * Left out: the ripple of the pump, its two capacitors after that look, and that a driver on a part without
 * supply lets go of its line. */
#include "nh_model.h"

#define WAIT (100 * NH_US) /* until the drivers are on, typical */
#define LIFT 2.0           /* V */
#define LEAST_SHARE 0.75   /* what 35 nF leave of LIFT after WAIT */
#define PUMPED 5.5         /* V */
#define MIDDLE 1.5         /* V, between the typical thresholds of the line */
#define LOOK (100 * NH_US)

typedef struct transceiver {
    nh_time send[2], receive[2], look; /* NH_NEVER: nothing is on its way */
    bool sends[2], receives[2];        /* high */
    bool line[2];                      /* what was seen last */
    bool on;
} transceiver;

static const int drivers[2] = {PIN_T1IN, PIN_T2IN}, lines[2] = {PIN_R1IN, PIN_R2IN},
                 outputs[2] = {PIN_R1OUT, PIN_R2OUT}, wants[2] = {ELEM_WANT1_VOLTS, ELEM_WANT2_VOLTS};

static nh_time ticks(double seconds) {
    return (nh_time)(seconds * 1e12 + 0.5);
}

static void ask(nh_part *p, const transceiver *t) {
    nh_time next = t->look;
    for (int i = 0; i < 2; i++) {
        next = t->send[i] < next ? t->send[i] : next;
        next = t->receive[i] < next ? t->receive[i] : next;
    }
    nh_wake_at(p, next);
}

static void set_driver(nh_part *p, const transceiver *t, int i) {
    nh_tune(p, wants[i], !t->on ? 0 : t->sends[i] ? -PUMPED : PUMPED);
}

static void pump(nh_part *p, transceiver *t) {
    if (nh_volts(p, PIN_C1N) < LEAST_SHARE * LIFT || nh_volts(p, PIN_C2N) < LEAST_SHARE * LIFT) {
        nh_fault(p, "the charge pump has no capacitor of 100 nF %s: there are no +-5.5 V for the line",
                 nh_volts(p, PIN_C1N) < LEAST_SHARE * LIFT ? "from C1P to C1N" : "from C2P to C2N");
        return;
    }
    t->on = true;
    nh_tune(p, ELEM_UP_VOLTS, PUMPED);
    nh_tune(p, ELEM_DOWN_VOLTS, -PUMPED);
    for (int i = 0; i < 2; i++) {
        t->sends[i] = nh_level(p, drivers[i]);
        set_driver(p, t, i);
        nh_drive(p, outputs[i], t->receives[i] ? NH_LOW : NH_HIGH);
    }
}

static void load(nh_part *p) {
    double amps = nh_amps(p, ELEMENT_UP) - nh_amps(p, ELEMENT_DOWN);
    nh_load(p, PIN_VCC, nh_param(p, PARAM_QUIET) + (amps > 0 ? 2 * amps : 0));
}

static void power(nh_part *p, void *state, bool on) {
    transceiver *t = state;
    if (!on) {
        nh_tune(p, ELEM_UP_VOLTS, 0);
        nh_tune(p, ELEM_DOWN_VOLTS, 0);
        nh_tune(p, ELEM_PUSH1_VOLTS, 0);
        nh_tune(p, ELEM_PUSH2_VOLTS, 0);
        nh_tune(p, wants[0], 0);
        nh_tune(p, wants[1], 0);
        return;
    }
    *t = (transceiver){.look = nh_now(p) + WAIT};
    for (int i = 0; i < 2; i++) {
        t->send[i] = t->receive[i] = NH_NEVER;
        t->receives[i] = t->line[i] = nh_volts(p, lines[i]) > MIDDLE;
        nh_drive(p, outputs[i], t->receives[i] ? NH_LOW : NH_HIGH);
    }
    nh_tune(p, ELEM_PUSH1_VOLTS, LIFT);
    nh_tune(p, ELEM_PUSH2_VOLTS, LIFT);
    nh_load(p, PIN_VCC, nh_param(p, PARAM_QUIET));
    ask(p, t);
}

static void wake(nh_part *p, void *state) {
    transceiver *t = state;
    nh_time now = nh_now(p);
    if (now >= t->look) {
        if (t->on)
            load(p);
        else
            pump(p, t);
        t->look = t->on ? now + LOOK : NH_NEVER;
    }
    for (int i = 0; i < 2; i++) {
        if (now >= t->send[i]) {
            t->send[i] = NH_NEVER;
            t->sends[i] = nh_level(p, drivers[i]);
            set_driver(p, t, i);
        }
        if (now >= t->receive[i]) {
            t->receive[i] = NH_NEVER;
            t->receives[i] = t->line[i];
            nh_drive(p, outputs[i], t->receives[i] ? NH_LOW : NH_HIGH);
        }
    }
    ask(p, t);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    transceiver *t = state;
    for (int i = 0; i < 2; i++) {
        if (pin == drivers[i] && t->on && t->send[i] == NH_NEVER)
            t->send[i] = nh_now(p) + ticks(nh_param(p, PARAM_SEND));
        if (pin == lines[i]) {
            t->line[i] = high;
            if (t->receive[i] == NH_NEVER)
                t->receive[i] = nh_now(p) + ticks(nh_param(p, PARAM_RECEIVE));
        }
    }
    ask(p, t);
}

const nh_model rs232 = {
    .name = "rs232",
    .state_size = sizeof(transceiver),
    .power = power,
    .wake = wake,
    .edge = edge,
};
