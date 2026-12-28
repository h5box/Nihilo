/* RS-232 transceivers with a charge pump, all ways upside down: bits pass one by one, as levels in the circuit.
 *
 * The pump is two sources that come up once its capacitors are found: at power-up the model lifts C1P and C2P, and a
 * capacitor takes C1N and C2N along, which resistors then pull down. How far they are after WAIT says how large it is.
 * What the pump gives is taken twice from VCC, for that is what one that doubles does.
 *
 * With a pin that forces it off it sleeps while that is low, and where another one does not force it on also while no
 * line has a level of the standard. That is looked at every LOOK, for a level below ground makes no edge here.
 *
 * Left out: the ripple of the pump, its two capacitors after that look, and that a driver without supply or asleep lets
 * go of its line. */
#include "names.h"
#include "nh_model.h"

#define WAIT (100 * NH_US) /* until the drivers are on */
#define LIFT 2.0           /* V */
#define LEAST_SHARE 0.75   /* what a third of the capacitor leaves of LIFT after WAIT */
#define LOOK (100 * NH_US)
#define GLANCE (10 * NH_US)
#define SILENT 0.3           /* V, below which nothing drives the line */
#define VALID 2.7            /* V, from which on something does */
#define SILENCE (30 * NH_US) /* until it believes that */

#if defined PIN_T2IN
#define WAYS 2
#else
#define WAYS 1
#endif

typedef struct transceiver {
    nh_time send[WAYS], receive[WAYS], look; /* NH_NEVER: nothing is on its way */
    nh_time glance, silent;                  /* when to look at the line, and since when it is silent */
    bool sends[WAYS], receives[WAYS];        /* high */
    bool line[WAYS];                         /* what was seen last */
    bool on;                                 /* the pump */
    bool asleep, valid;
} transceiver;

static const int drivers[] = {PIN_T1IN,
#if WAYS > 1
                              PIN_T2IN
#endif
},
                 lines[] = {PIN_R1IN,
#if WAYS > 1
                            PIN_R2IN
#endif
},
                 outputs[] = {PIN_R1OUT,
#if WAYS > 1
                              PIN_R2OUT
#endif
},
                 wants[] = {ELEM_WANT1_VOLTS,
#if WAYS > 1
                            ELEM_WANT2_VOLTS
#endif
};

static nh_time ticks(double seconds) {
    return (nh_time)(seconds * 1e12 + 0.5);
}

static void ask(nh_part *p, const transceiver *t) {
    nh_time next = t->look < t->glance ? t->look : t->glance;
    for (int i = 0; i < WAYS; i++) {
        next = t->send[i] < next ? t->send[i] : next;
        next = t->receive[i] < next ? t->receive[i] : next;
    }
    nh_wake_at(p, next);
}

static void set_driver(nh_part *p, const transceiver *t, int i) {
    double pumped = nh_param(p, PARAM_PUMPED);
    nh_tune(p, wants[i], !t->on ? 0 : t->sends[i] ? -pumped : pumped);
}

static void tell(nh_part *p, const transceiver *t, int i) {
    nh_out says = t->receives[i] ? NH_LOW : NH_HIGH;
#if defined PIN_NEN
    if (nh_level(p, PIN_NEN))
        says = NH_Z;
#endif
    nh_drive(p, outputs[i], says);
}

static void drain(nh_part *p, bool on) {
    double pumped = on ? nh_param(p, PARAM_PUMPED) : 0;
    nh_tune(p, ELEM_UP_VOLTS, pumped);
    nh_tune(p, ELEM_DOWN_VOLTS, -pumped);
}

static void pump(nh_part *p, transceiver *t) {
    if (nh_volts(p, PIN_C1N) < LEAST_SHARE * LIFT || nh_volts(p, PIN_C2N) < LEAST_SHARE * LIFT) {
        nh_fault(p, "the charge pump has no capacitor of %g nF %s: there are no volts for the line",
                 1e9 * nh_param(p, PARAM_FLIES),
                 nh_volts(p, PIN_C1N) < LEAST_SHARE * LIFT ? "at the first pair of its pins"
                                                           : "at the second pair of its pins");
        return;
    }
    t->on = true;
    drain(p, true);
    for (int i = 0; i < WAYS; i++) {
        t->sends[i] = nh_level(p, drivers[i]);
        set_driver(p, t, i);
    }
}

static void load(nh_part *p) {
    double amps = nh_amps(p, ELEMENT_UP) - nh_amps(p, ELEMENT_DOWN);
    nh_load(p, PIN_VCC, nh_param(p, PARAM_QUIET) + (amps > 0 ? 2 * amps : 0));
}

static void begin(nh_part *p, transceiver *t) {
    t->asleep = false;
    t->look = nh_now(p) + WAIT;
    nh_tune(p, ELEM_PUSH1_VOLTS, LIFT);
    nh_tune(p, ELEM_PUSH2_VOLTS, LIFT);
    nh_load(p, PIN_VCC, nh_param(p, PARAM_QUIET));
}

static void stop(nh_part *p, transceiver *t) {
    t->on = false;
    t->look = NH_NEVER;
    drain(p, false);
    nh_tune(p, ELEM_PUSH1_VOLTS, 0);
    nh_tune(p, ELEM_PUSH2_VOLTS, 0);
    for (int i = 0; i < WAYS; i++) {
        t->send[i] = NH_NEVER;
        nh_tune(p, wants[i], 0);
    }
}

#if defined PIN_NFORCEOFF
static void decide(nh_part *p, transceiver *t) {
    bool awake = nh_level(p, PIN_NFORCEOFF) && (nh_level(p, PIN_FORCEON) || t->valid);
    if (awake && t->asleep) {
        begin(p, t);
    } else if (!awake && !t->asleep) {
        t->asleep = true;
        stop(p, t);
        nh_load(p, PIN_VCC, nh_param(p, PARAM_SLEEPS));
    }
}

static void glance(nh_part *p, transceiver *t) {
    nh_time now = nh_now(p);
    double volts = nh_volts(p, lines[0]);
    volts = volts < 0 ? -volts : volts;
    if (volts >= SILENT)
        t->silent = NH_NEVER;
    else if (t->silent == NH_NEVER)
        t->silent = now;
    if (volts > VALID)
        t->valid = true;
    else if (t->silent != NH_NEVER && now - t->silent >= SILENCE)
        t->valid = false;
    nh_drive(p, PIN_NINVALID, t->valid ? NH_HIGH : NH_LOW);
    t->glance = now + GLANCE;
}
#endif

static void power(nh_part *p, void *state, bool on) {
    transceiver *t = state;
    if (!on) {
        stop(p, t);
        return;
    }
    *t = (transceiver){.look = NH_NEVER, .glance = NH_NEVER, .silent = NH_NEVER, .asleep = true};
    for (int i = 0; i < WAYS; i++) {
        t->send[i] = t->receive[i] = NH_NEVER;
        t->receives[i] = t->line[i] = nh_volts(p, lines[i]) > nh_param(p, PARAM_MIDDLE);
        tell(p, t, i);
    }
#if defined PIN_NFORCEOFF
    nh_load(p, PIN_VCC, nh_param(p, PARAM_SLEEPS));
    glance(p, t);
    decide(p, t);
#else
    begin(p, t);
#endif
    ask(p, t);
}

static void wake(nh_part *p, void *state) {
    transceiver *t = state;
    nh_time now = nh_now(p);
#if defined PIN_NFORCEOFF
    if (now >= t->glance) {
        glance(p, t);
        decide(p, t);
    }
#endif
    if (now >= t->look) {
        if (t->on)
            load(p);
        else
            pump(p, t);
        t->look = t->on ? now + LOOK : NH_NEVER;
    }
    for (int i = 0; i < WAYS; i++) {
        if (now >= t->send[i]) {
            t->send[i] = NH_NEVER;
            t->sends[i] = nh_level(p, drivers[i]);
            set_driver(p, t, i);
        }
        if (now >= t->receive[i]) {
            t->receive[i] = NH_NEVER;
            t->receives[i] = t->line[i];
            tell(p, t, i);
        }
    }
    ask(p, t);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    transceiver *t = state;
#if defined PIN_NFORCEOFF
    if (pin == PIN_NFORCEOFF || pin == PIN_FORCEON)
        decide(p, t);
#endif
    for (int i = 0; i < WAYS; i++) {
#if defined PIN_NEN
        if (pin == PIN_NEN)
            tell(p, t, i);
#endif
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

const nh_model rs232_model = {
    .name = "rs232",
    .state_size = sizeof(transceiver),
    .power = power,
    .wake = wake,
    .edge = edge,
};
