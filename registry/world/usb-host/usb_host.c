/* A USB-C source with a cable. It pulls up the one CC wire of the cable, waits
 * until the 5.1 kohm of a device hold it down, and only then puts its voltage on
 * VBUS. Numbers from the USB Type-C specification, release 2.5. */
#include "nh_model.h"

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

typedef struct source {
    bool plugged, flipped;
    bool on;
    bool overload; /* seen at the last look, too */
    bool excused;  /* the log has the reason why there is no power */
    bool blamed;   /* the log has the overload */
    nh_time seen;  /* when CC became what it is */
    bool device;   /* namely held down by a device */
} source;

static double cc_volts(nh_part *p, const source *s) {
    return nh_volts(p, s->flipped ? PIN_CC2 : PIN_CC1);
}

static void set_gate(nh_part *p, source *s, bool on) {
    s->on = on;
    s->overload = false;
    nh_tune(p, ELEM_GATE_CLOSED, on);
}

/* The cable has just been moved: everything starts anew. */
static void plug(nh_part *p, source *s) {
    s->plugged = nh_stimulus(p, STIM_CONNECTED) >= 0.5;
    s->flipped = nh_stimulus(p, STIM_FLIPPED) >= 0.5;
    s->device = s->excused = s->blamed = false;
    s->seen = nh_now(p);
    set_gate(p, s, false);
    nh_tune(p, ELEM_SIDE1_CLOSED, s->plugged && !s->flipped);
    nh_tune(p, ELEM_SIDE2_CLOSED, s->plugged && s->flipped);
    nh_wake_at(p, s->plugged ? nh_now(p) + LOOK_AGAIN : NH_NEVER);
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
    double cc = cc_volts(p, s);
    s->excused = true;
    nh_note(p, "%s: %.2f V on CC%d, where 5.1 kohm to ground make %.1f to %.1f V; VBUS stays off",
            cc < nh_param(p, PARAM_CC_MOST) ? "no device, but something else" : "no device", cc, s->flipped ? 2 : 1,
            nh_param(p, PARAM_DEVICE_LEAST), nh_param(p, PARAM_DEVICE_MOST));
}

/* One look may fall into the moment when capacitors are being charged. */
static void watch_current(nh_part *p, source *s) {
    double amps = (nh_stimulus(p, STIM_VOLTS) - nh_volts(p, PIN_VBUS)) / SOURCE_OHMS;
    double offered = nh_param(p, PARAM_OFFERS);
    bool before = s->overload;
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
    if (on)
        plug(p, state);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    const source *s = state;
    bool turned = value >= 0.5;
    if ((index == STIM_CONNECTED && turned != s->plugged) || (index == STIM_FLIPPED && turned != s->flipped))
        plug(p, state);
}

const nh_model usb_host = {
    .name = "usb_host",
    .state_size = sizeof(source),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
