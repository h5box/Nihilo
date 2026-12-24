/* A USB-C source with a cable. It pulls up the one CC wire of the cable, waits
 * until the 5.1 kohm of a device hold it down, and only then puts its voltage on
 * VBUS. Numbers from the USB Type-C specification, release 2.5. */
#include "nh_model.h"

#include <math.h>

/* What the voltage on CC says is in offers.csv. With 22 kohm to 5 V (table 4-38) a
 * device makes 0.713 to 1.32 V of it, a cable with a chip or an accessory less than
 * 0.3 V, and nobody more than 1.44 V. */

/* A device has to be there for 100 to 200 ms (tCCDebounce); that it has gone must
 * be noticed within 20 ms (tSRCDisconnect). */
#define ATTACHED (150 * NH_MS)
#define LOOK_AGAIN (5 * NH_MS)
#define PATIENCE (500 * NH_MS) /* then the log says why there is no power */

/* What the switch in the source lets through of what is offered. */
#define LIMIT 1.1
/* `mains` and `gate` of the package together. */
#define SOURCE_OHMS 0.2

/* Above that it does not switch on (vSafe0V). */
#define DISCHARGED_VOLTS 0.8

/* So much more than the least that VBUS has had since the source let go of it is no
 * charge that is left over: something feeds it. Capacitors behind a coil or a diode
 * may still share theirs out for a while; that is waited for. */
#define FED_VOLTS 0.3
#define SHARED_OUT (100 * NH_MS)

/* Current into the source: what counts, and from which voltage on it has one of its
 * own to compare with (vSafe5V begins at 4.75 V). */
#define BACK_AMPS 0.02
#define OWN_VOLTS 4.75

typedef struct source {
    bool plugged, flipped, marked;
    bool on;
    bool overload; /* seen at the last look, too */
    bool excused;  /* the log has the reason why there is no power */
    bool blamed;   /* the log has the overload */
    bool backward; /* current flowed into the source at the last look, too */
    bool fed;      /* the log says that the device feeds the cable */
    double lowest; /* volts on VBUS since the source let go */
    nh_time off;   /* when that was */
    nh_time seen;  /* when CC became what it is */
    bool device;   /* namely held down by a device */
} source;

static double cc_volts(nh_part *p, const source *s) {
    return nh_volts(p, s->flipped ? PIN_CC2 : PIN_CC1);
}

static void set_gate(nh_part *p, source *s, bool on) {
    if (s->on && !on) {
        s->lowest = INFINITY;
        s->off = nh_now(p);
    }
    s->on = on;
    s->overload = s->backward = false;
    nh_tune(p, ELEM_GATE_CLOSED, on);
    nh_tune(p, ELEM_BLEED_CLOSED, !on);
}

/* The cable has just been moved: everything starts anew. */
static void plug(nh_part *p, source *s) {
    s->plugged = nh_stimulus(p, STIM_CONNECTED) >= 0.5;
    s->flipped = nh_stimulus(p, STIM_FLIPPED) >= 0.5;
    s->marked = nh_stimulus(p, STIM_MARKED) >= 0.5;
    s->device = s->excused = s->blamed = false;
    s->seen = nh_now(p);
    set_gate(p, s, false);
    nh_tune(p, ELEM_SIDE1_CLOSED, s->plugged && !s->flipped);
    nh_tune(p, ELEM_SIDE2_CLOSED, s->plugged && s->flipped);
    nh_tune(p, ELEM_MARKED1_CLOSED, s->plugged && s->marked && s->flipped);
    nh_tune(p, ELEM_MARKED2_CLOSED, s->plugged && s->marked && !s->flipped);
    nh_wake_at(p, nh_now(p) + LOOK_AGAIN);
}

static void look_for_device(nh_part *p, source *s) {
    double cc = cc_volts(p, s);
    bool device = cc > nh_param(p, PARAM_CC_LEAST) && cc < nh_param(p, PARAM_CC_MOST);
    if (device == s->device)
        return;
    s->device = device;
    s->seen = nh_now(p);
    if (!device)
        set_gate(p, s, false);
}

/* The port of a computer that is off lives on that, and one that is on may break. */
static void blame_the_feeder(nh_part *p, source *s, const char *when) {
    if (!s->fed)
        nh_fault(p,
                 "the device feeds VBUS from behind: %.1f V %s. No device may do that: let a diode or a switch that "
                 "blocks both ways stand between VBUS and every other supply",
                 nh_volts(p, PIN_VBUS), when);
    s->fed = s->excused = true;
}

static void look_for_feeder(nh_part *p, source *s) {
    double volts = nh_volts(p, PIN_VBUS);
    if (nh_now(p) - s->off < SHARED_OUT)
        return;
    if (volts < s->lowest)
        s->lowest = volts;
    if (s->plugged && volts > DISCHARGED_VOLTS && volts > s->lowest + FED_VOLTS)
        blame_the_feeder(p, s, "though this source is not on");
}

static void switch_on(nh_part *p, source *s) {
    double volts = nh_volts(p, PIN_VBUS);
    if (volts > DISCHARGED_VOLTS) {
        if (!s->excused)
            nh_note(p,
                    "VBUS is at %.1f V: the source waits until it is below %.1f V, but the device feeds it, or still "
                    "holds a charge",
                    volts, DISCHARGED_VOLTS);
        s->excused = true;
        return;
    }
    set_gate(p, s, true);
}

static void explain(nh_part *p, source *s) {
    double cc = cc_volts(p, s), other = nh_volts(p, s->flipped ? PIN_CC1 : PIN_CC2);
    s->excused = true;
    if (s->marked && other > 0.05 && fabs(cc - other) < 0.01) {
        nh_fault(p,
                 "no power through a cable with a chip in it: CC1 and CC2 of the socket are joined, so the 1 kohm of "
                 "that chip lies beside the 5.1 kohm of the device and makes %.2f V of what should be %.1f to %.1f V. "
                 "Each contact needs a resistor of its own",
                 cc, nh_param(p, PARAM_DEVICE_LEAST), nh_param(p, PARAM_DEVICE_MOST));
        return;
    }
    nh_note(p, "%s: %.2f V on CC%d, where 5.1 kohm to ground make %.1f to %.1f V; VBUS stays off",
            cc < nh_param(p, PARAM_CC_MOST) ? "no device, but something else" : "no device", cc, s->flipped ? 2 : 1,
            nh_param(p, PARAM_DEVICE_LEAST), nh_param(p, PARAM_DEVICE_MOST));
}

/* One look may fall into the moment when capacitors are being charged. */
static void watch_current(nh_part *p, source *s) {
    double amps = (nh_stimulus(p, STIM_VOLTS) - nh_volts(p, PIN_VBUS)) / SOURCE_OHMS;
    double offered = nh_param(p, PARAM_OFFERS);
    bool before = s->overload, backward = s->backward;
    s->backward = amps < -BACK_AMPS && nh_stimulus(p, STIM_VOLTS) >= OWN_VOLTS;
    if (backward && s->backward)
        blame_the_feeder(p, s, "against what the source gives");
    s->overload = amps > offered * LIMIT;
    if (!before || !s->overload)
        return;
    set_gate(p, s, false);
    s->seen = nh_now(p);
    if (!s->blamed)
        nh_fault(p, "%.2f A taken from a source that offers %.1f A: it switches off", amps, offered);
    s->blamed = true;
}

static void wake(nh_part *p, void *state) {
    source *s = state;
    nh_time since;
    if (!s->on)
        look_for_feeder(p, s);
    if (!s->plugged) {
        nh_wake_at(p, nh_now(p) + LOOK_AGAIN);
        return;
    }
    look_for_device(p, s);
    since = nh_now(p) - s->seen;
    if (s->on)
        watch_current(p, s);
    else if (s->device && since >= ATTACHED)
        switch_on(p, s);
    else if (!s->device && since >= PATIENCE && !s->excused)
        explain(p, s);
    nh_wake_at(p, nh_now(p) + LOOK_AGAIN);
}

static void power(nh_part *p, void *state, bool on) {
    source *s = state;
    if (!on)
        return;
    /* Nothing is charged at the very start. Later the device may still have some of it, and gets
     * more until the switch, closed when the source went off, has opened. */
    s->lowest = nh_now(p) == 0 ? 0 : INFINITY;
    s->off = nh_now(p);
    plug(p, s);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    const source *s = state;
    bool turned = value >= 0.5;
    if ((index == STIM_CONNECTED && turned != s->plugged) || (index == STIM_FLIPPED && turned != s->flipped) ||
        (index == STIM_MARKED && turned != s->marked))
        plug(p, state);
}

const nh_model usb_host = {
    .name = "usb_host",
    .state_size = sizeof(source),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
