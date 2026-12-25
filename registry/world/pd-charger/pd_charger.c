/* A charger with USB Power Delivery. It pulls up the one CC wire of its cable, gives 5 V once a device
 * holds that down, says what else it has, and changes to what the device asks for. Times from the USB
 * Power Delivery specification, revision 3.0, table 6-68, and the USB Type-C specification.
 *
 * Left out: voltages in small steps (PPS), the extended range above 20 V, a source that becomes a sink,
 * and a drooping output: it holds its voltage until it switches off. */
#include "nh_model.h"

#include "model/usbpd/usbpd.h"

/* 10 kohm to 5 V, and 5.1 kohm at the other end: 1.31 to 2.04 V (table 4-38). */
#define DEVICE_LEAST 0.85
#define DEVICE_MOST 2.45
#define ATTACHED (150 * NH_MS) /* tCCDebounce */
#define LOOK_AGAIN (5 * NH_MS)
#define SAFE_VOLTS 0.8             /* vSafe0V */
#define FIRST_OFFER (100 * NH_MS)  /* tFirstSourceCap, 250 ms at most */
#define NEXT_OFFER (150 * NH_MS)   /* tTypeCSendSourceCap */
#define OFFERS 50                  /* nCapsCount */
#define BEFORE_CHANGE (30 * NH_MS) /* tSrcTransition */
#define RECOVER (700 * NH_MS)      /* tSrcRecover */
#define PATIENCE (30 * NH_MS)      /* tSenderResponse */
/* 1 V in 1 ms, an estimate; 30 V in 1 ms are allowed (vSrcSlewPos). */
#define SLOPE_STEP (250 * NH_US)
#define SLOPE_VOLTS 0.25
/* What the switch lets through of what is agreed, and `mains` and `gate` together. */
#define LIMIT 1.1
#define SOURCE_OHMS 0.15
#define USUAL 5.0 /* of `level` */
#define HIGHEST 5.5
/* A charger whose mains is gone, or whose cable has broken: an estimate. */
#define GIVES_UP 0.6
#define BACK 0.8

typedef struct charger {
    usbpd line;
    bool plugged, on, device, overload, blamed, excused;
    bool agreed;     /* on something with the device */
    bool resetting;  /* the hard reset is on the wire */
    uint8_t offered; /* so many times without an answer */
    uint8_t count, place, next;
    uint32_t offers[USBPD_OBJECTS];
    double volts, aim, amps, next_amps;
    nh_time seen, look, offer_at, change_at, slope_at, back_at, answer_by;
} charger;

static double cc_volts(nh_part *p, const charger *c) {
    return nh_volts(p, c->line.wire ? PIN_CC2 : PIN_CC1);
}

/* What comes out where `volts` are agreed. vSafe5V reaches from 4.75 to 5.5 V, every other step 5 % to either side
 * (vSrcNew): `level` at 5.5 V is the highest that the standard allows for what is agreed. */
static double given(nh_part *p, double volts) {
    double level = nh_stimulus(p, STIM_LEVEL), most = volts > USUAL ? 0.05 * volts : HIGHEST - USUAL;
    return level > USUAL ? volts + (level - USUAL) / (HIGHEST - USUAL) * most : volts * level / USUAL;
}

static void set_volts(nh_part *p, charger *c, double volts) {
    c->volts = volts;
    nh_tune(p, ELEM_MAINS_VOLTS, given(p, volts));
}

static void switch_off(nh_part *p, charger *c) {
    unsigned wire = c->line.wire;
    c->on = c->agreed = c->overload = c->resetting = false;
    c->place = c->next = 0;
    c->offer_at = c->change_at = c->slope_at = c->answer_by = NH_NEVER;
    c->aim = 5;
    nh_tune(p, ELEM_GATE_CLOSED, 0);
    nh_tune(p, ELEM_DRAIN_CLOSED, 1);
    set_volts(p, c, 5);
    usbpd_close(p, &c->line);
    c->line.wire = (uint8_t)wire;
}

static void switch_on(nh_part *p, charger *c) {
    if (nh_volts(p, PIN_VBUS) > SAFE_VOLTS) {
        if (!c->excused)
            nh_note(p, "VBUS is at %.1f V: the charger waits until it is below %.1f V", nh_volts(p, PIN_VBUS),
                    SAFE_VOLTS);
        c->excused = true;
        return;
    }
    c->on = true;
    c->offered = 0;
    c->amps = usbpd_amps(c->offers[0]);
    nh_tune(p, ELEM_DRAIN_CLOSED, 0);
    nh_tune(p, ELEM_GATE_CLOSED, 1);
    usbpd_open(&c->line, true, c->line.wire);
    if (nh_stimulus(p, STIM_SPEAKS) >= 0.5)
        c->offer_at = nh_now(p) + FIRST_OFFER;
}

static void plug(nh_part *p, charger *c) {
    bool flipped = nh_stimulus(p, STIM_FLIPPED) >= 0.5;
    switch_off(p, c);
    c->plugged = nh_stimulus(p, STIM_CONNECTED) >= 0.5;
    c->line.wire = flipped;
    c->device = c->blamed = c->excused = false;
    c->seen = nh_now(p);
    c->back_at = 0;
    c->look = c->plugged ? nh_now(p) + LOOK_AGAIN : NH_NEVER;
    nh_tune(p, ELEM_SIDE1_CLOSED, c->plugged && !flipped);
    nh_tune(p, ELEM_SIDE2_CLOSED, c->plugged && flipped);
    /* A cable that is not there drains nothing. */
    nh_tune(p, ELEM_DRAIN_CLOSED, c->plugged);
}

/* ---------------------------------------------------------------- on the wire */

static void offer(nh_part *p, charger *c) {
    c->offer_at = NH_NEVER;
    c->offered++;
    usbpd_say(p, &c->line, USBPD_SOURCE, c->offers, c->count);
}

static void agree(nh_part *p, charger *c, uint32_t request) {
    unsigned place = usbpd_place(request);
    double amps = usbpd_wanted(request);
    c->answer_by = NH_NEVER;
    if (!place || place > c->count || amps > usbpd_amps(c->offers[place - 1]) + 1e-6) {
        nh_note(p, "refuses offer %u with %.2f A", place, amps);
        usbpd_say(p, &c->line, USBPD_REJECT, NULL, 0);
        return;
    }
    c->next = (uint8_t)place;
    c->next_amps = amps;
    usbpd_say(p, &c->line, USBPD_ACCEPT, NULL, 0);
}

static void usbpd_heard(nh_part *p, void *state, unsigned kind, const uint32_t *objects, unsigned count) {
    charger *c = state;
    (void)count;
    switch (kind) {
    case USBPD_REQUEST:
        agree(p, c, objects[0]);
        break;
    case USBPD_GET_SOURCE:
        offer(p, c);
        break;
    case USBPD_SOFT_RESET:
        usbpd_say(p, &c->line, USBPD_ACCEPT, NULL, 0);
        c->offer_at = nh_now(p) + 5 * NH_MS;
        break;
    case USBPD_ACCEPT:
    case USBPD_SINK:
    case USBPD_NOT_SUPPORTED:
        break;
    default:
        usbpd_say(p, &c->line, USBPD_NOT_SUPPORTED, NULL, 0);
    }
}

static void usbpd_sent(nh_part *p, void *state, unsigned kind) {
    charger *c = state;
    if (kind == USBPD_SOURCE)
        c->answer_by = nh_now(p) + PATIENCE;
    else if (kind == USBPD_ACCEPT && c->next)
        c->change_at = nh_now(p) + BEFORE_CHANGE;
}

static void usbpd_lost(nh_part *p, void *state, unsigned kind) {
    charger *c = state;
    if (kind == USBPD_SOURCE && !c->agreed && c->offered < OFFERS)
        c->offer_at = nh_now(p) + NEXT_OFFER;
}

static void usbpd_reset(nh_part *p, void *state) {
    charger *c = state;
    nh_note(p, "hard reset: takes the voltage away and begins again");
    switch_off(p, c);
    c->back_at = nh_now(p) + RECOVER;
}

/* ------------------------------------------------------------------------ time */

static void change(nh_part *p, charger *c) {
    c->change_at = NH_NEVER;
    c->aim = usbpd_volts(c->offers[c->next - 1]);
    c->slope_at = nh_now(p);
}

static void slope(nh_part *p, charger *c) {
    double left = c->aim - c->volts;
    if (left > SLOPE_VOLTS || left < -SLOPE_VOLTS) {
        set_volts(p, c, c->volts + (left > 0 ? SLOPE_VOLTS : -SLOPE_VOLTS));
        /* Downwards the capacitors of the device have to be emptied. */
        nh_tune(p, ELEM_DRAIN_CLOSED, left < 0);
        c->slope_at = nh_now(p) + SLOPE_STEP;
        return;
    }
    set_volts(p, c, c->aim);
    nh_tune(p, ELEM_DRAIN_CLOSED, 0);
    c->slope_at = NH_NEVER;
    c->place = c->next;
    c->next = 0;
    c->amps = c->next_amps;
    c->agreed = true;
    nh_note(p, "gives %.0f V, %.2f A", c->volts, c->amps);
    usbpd_say(p, &c->line, USBPD_READY, NULL, 0);
}

static void look(nh_part *p, charger *c) {
    c->look = nh_now(p) + LOOK_AGAIN;
    /* What is on the wire now may be a message. */
    if (c->line.open && (c->line.sending || nh_now(p) - c->line.edge < 20 * NH_US))
        return;
    double cc = cc_volts(p, c);
    bool device = cc > DEVICE_LEAST && cc < DEVICE_MOST;
    if (device != c->device) {
        c->device = device;
        c->seen = nh_now(p);
        if (!device)
            switch_off(p, c);
    }
    double share = nh_stimulus(p, STIM_LEVEL) / USUAL;
    if (!c->on) {
        if (device && share > BACK && nh_now(p) - c->seen >= ATTACHED && nh_now(p) >= c->back_at)
            switch_on(p, c);
        return;
    }
    if (share < GIVES_UP) {
        switch_off(p, c);
        c->back_at = nh_now(p) + RECOVER;
        return;
    }
    double amps = (given(p, c->volts) - nh_volts(p, PIN_VBUS)) / SOURCE_OHMS;
    bool before = c->overload;
    c->overload = amps > c->amps * LIMIT;
    if (!before || !c->overload)
        return;
    if (!c->blamed)
        nh_fault(p, "%.2f A taken where %.2f A were agreed: it switches off", amps, c->amps);
    c->blamed = true;
    switch_off(p, c);
    c->back_at = nh_now(p) + RECOVER;
}

static void next_wake(nh_part *p, const charger *c) {
    const nh_time times[] = {c->look, c->offer_at, c->change_at, c->slope_at, c->answer_by};
    nh_time t = usbpd_due(&c->line);
    for (unsigned i = 0; i < sizeof times / sizeof times[0]; i++)
        if (times[i] < t)
            t = times[i];
    nh_wake_at(p, t);
}

static void wake(nh_part *p, void *state) {
    charger *c = state;
    nh_time now = nh_now(p);
    usbpd_wake(p, state, &c->line);
    if (now >= c->look)
        look(p, c);
    if (now >= c->offer_at)
        offer(p, c);
    if (now >= c->change_at)
        change(p, c);
    if (now >= c->slope_at)
        slope(p, c);
    if (now >= c->answer_by) {
        nh_note(p, "the device has asked for nothing: hard reset");
        c->answer_by = NH_NEVER;
        usbpd_hard_reset(p, &c->line);
        c->resetting = true;
    }
    if (c->resetting && !c->line.sending) {
        switch_off(p, c);
        c->back_at = now + RECOVER;
    }
    next_wake(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    charger *c = state;
    (void)high;
    usbpd_edge(p, state, &c->line, pin);
    next_wake(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    static const struct {
        double volts;
        int amps;
    } STEPS[] = {{9, PARAM_AMPS_9}, {12, PARAM_AMPS_12}, {15, PARAM_AMPS_15}, {20, PARAM_AMPS_20}};
    charger *c = state;
    if (!on)
        return;
    c->offers[c->count++] = usbpd_offer(5, 3);
    for (unsigned i = 0; i < sizeof STEPS / sizeof STEPS[0]; i++)
        if (nh_param(p, STEPS[i].amps) > 0)
            c->offers[c->count++] = usbpd_offer(STEPS[i].volts, nh_param(p, STEPS[i].amps));
    plug(p, c);
    next_wake(p, c);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    charger *c = state;
    (void)value;
    if (index == STIM_LEVEL)
        set_volts(p, c, c->volts);
    if (index != STIM_CONNECTED && index != STIM_FLIPPED)
        return;
    bool plugged = nh_stimulus(p, STIM_CONNECTED) >= 0.5, flipped = nh_stimulus(p, STIM_FLIPPED) >= 0.5;
    if (plugged != c->plugged || flipped != !!c->line.wire)
        plug(p, c);
    next_wake(p, c);
}

const nh_model pd_charger = {
    .name = "pd_charger",
    .state_size = sizeof(charger),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
};
