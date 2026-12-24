/* STUSB4500, after DS12499 Rev 5. What it says on the CC wire is in model/usbpd/sink.h.
 *
 * Its look at VBUS every millisecond is an estimate, as is the length of the error recovery, of which the
 * maker says "several tens of milliseconds". */
#include "nh_model.h"

#include "model/usbpd/sink.h"

#define LOAD_TIME (30 * NH_MS) /* TLOAD */
#define LOOK_AGAIN NH_MS
#define DEBOUNCE (120 * NH_MS) /* tCCDebounce of the USB Type-C specification, 100 to 200 ms */
#define AWAY (10 * NH_MS)      /* tPDDebounce, 10 to 20 ms: a message makes the wire low for a moment */
#define PATIENCE (500 * NH_MS) /* tTypeCSinkWaitCap, 310 to 620 ms */
#define NO_WATCH (285 * NH_MS) /* tSrcReady */
#define EMPTY_TIME (756 * NH_MS)
#define LOWER_TIME (288 * NH_MS)
#define RECOVERY (50 * NH_MS)

#define USB_LEAST 3.3
#define USB_MOST 1.15 /* times 5 V */
#define PD_MOST 1.10
#define PD_LEAST 0.80
#define CC_MOST 6.0

typedef struct chip {
    sink sink;
    nh_time look, seen, wired_since, unwatched, drained, recovers, reset_at;
    uint8_t wish; /* of what it has, 0: no contract */
    uint8_t asked;
    double volts; /* that VBUS should have */
    bool runs, attached, wired, drains, told;
} chip;

static double wish_volts(nh_part *p, unsigned wish) {
    return wish == 3 ? nh_param(p, PARAM_VOLTS3) : wish == 2 ? nh_param(p, PARAM_VOLTS2) : 5;
}
static double wish_amps(nh_part *p, unsigned wish) {
    return nh_param(p, wish == 3 ? PARAM_AMPS3 : wish == 2 ? PARAM_AMPS2 : PARAM_AMPS1);
}

/* From the last wish down to the first: the voltage has to be the same, the current no less. */
static unsigned sink_choose(nh_part *p, void *state, const sink *s, double *amps) {
    chip *c = state;
    for (unsigned wish = (unsigned)nh_param(p, PARAM_WISHES); wish > 1; wish--)
        for (unsigned i = 0; i < s->count; i++) {
            double differs = usbpd_volts(s->offers[i]) - wish_volts(p, wish);
            if (!usbpd_fixed(s->offers[i]) || differs > 0.01 || differs < -0.01 ||
                usbpd_amps(s->offers[i]) < wish_amps(p, wish) - 0.005)
                continue;
            c->asked = (uint8_t)wish;
            *amps = wish_amps(p, wish);
            return i + 1;
        }
    c->asked = 1;
    *amps = wish_amps(p, 1);
    return 1;
}

static void drain(nh_part *p, chip *c, bool on, nh_time last) {
    c->drains = on;
    c->drained = on ? nh_now(p) + last : NH_NEVER;
    nh_tune(p, ELEM_DRAIN_CLOSED, on);
    nh_tune(p, ELEM_EMPTY_CLOSED, on);
}

static void show(nh_part *p, chip *c) {
    bool power = c->attached && (nh_param(p, PARAM_ABOVE5V) < 0.5 || c->wish > 1);
    nh_drive(p, PIN_VBUS_EN_SNK, power ? NH_LOW : NH_Z);
    nh_drive(p, PIN_ATTACH, c->attached ? NH_LOW : NH_Z);
    nh_drive(p, PIN_A_B_SIDE, c->attached && c->sink.line.wire ? NH_LOW : NH_Z);
}

static void flags(nh_part *p, unsigned wish) {
    nh_drive(p, PIN_POWER_OK2, wish == 2 ? NH_LOW : NH_Z);
    nh_drive(p, PIN_POWER_OK3, wish == 3 ? NH_LOW : NH_Z);
}

static void sink_changed(nh_part *p, void *state) {
    chip *c = state;
    if (c->sink.phase == SINK_ASKS) {
        flags(p, 0);
        c->wish = 0;
    } else if (c->sink.phase == SINK_CHANGES) {
        double next = wish_volts(p, c->asked);
        if (next < c->volts - 0.01)
            drain(p, c, true, LOWER_TIME);
        c->volts = next;
        c->unwatched = nh_now(p) + NO_WATCH;
    } else if (c->sink.phase == SINK_HAS && !c->sink.refused) {
        c->wish = c->asked;
        flags(p, c->wish);
    } else if (c->sink.phase == SINK_LISTENS || c->sink.phase == SINK_ALONE) {
        c->wish = 0;
        c->volts = 5;
    }
    show(p, c);
}

/* The flags stay until the next charger comes. */
static void detach(nh_part *p, chip *c) {
    if (c->attached)
        drain(p, c, true, EMPTY_TIME);
    c->attached = false;
    c->wish = 0;
    c->wired_since = nh_now(p);
    show(p, c);
}

static void terminate(nh_part *p, bool on) {
    nh_tune(p, ELEM_RD1_CLOSED, on);
    nh_tune(p, ELEM_RD2_CLOSED, on);
    nh_tune(p, ELEM_DB1_CLOSED, 0);
    nh_tune(p, ELEM_DB2_CLOSED, 0);
}

static void recover(nh_part *p, chip *c) {
    if (!c->told)
        nh_note(p, "more than 6 V at CC1 or CC2: it lets go of everything");
    c->told = true;
    detach(p, c);
    flags(p, 0);
    terminate(p, false);
    usbpd_close(p, &c->sink.line);
    nh_drive(p, PIN_GPIO, NH_LOW);
    c->recovers = nh_now(p) + RECOVERY;
}

static void begin(nh_part *p, chip *c) {
    terminate(p, true);
    nh_drive(p, PIN_GPIO, NH_Z);
    c->recovers = c->reset_at = c->unwatched = NH_NEVER;
    c->wired = false;
    sink_power(p, c, &c->sink);
}

static void look(nh_part *p, chip *c) {
    nh_time now = nh_now(p);
    double volts = nh_volts(p, PIN_VBUS_VS_DISCH);
    c->look = now + LOOK_AGAIN;
    if (nh_volts(p, PIN_CC1) > CC_MOST || nh_volts(p, PIN_CC2) > CC_MOST) {
        recover(p, c);
        return;
    }
    if (c->recovers != NH_NEVER) {
        if (now < c->recovers)
            return;
        begin(p, c);
    }
    if (c->drains && now >= c->drained)
        drain(p, c, false, 0);
    if (sink_wired(p))
        c->seen = now;
    bool wired = c->sink.phase != SINK_ALONE || (c->seen && now - c->seen < AWAY);
    if (wired != c->wired) {
        c->wired = wired;
        c->wired_since = now;
        if (!wired)
            detach(p, c);
    }
    if (!wired)
        return;
    if (now >= c->reset_at) {
        /* It has let go and hears no offer: the charger is told to begin again. */
        c->reset_at = NH_NEVER;
        usbpd_hard_reset(p, &c->sink.line);
        sink_go(p, c, &c->sink, SINK_LISTENS, NH_NEVER);
        return;
    }
    bool high = c->volts > 5.01;
    if (!c->attached) {
        bool good = volts > 5 * PD_LEAST && volts < 5 * USB_MOST;
        if (!good || now - c->wired_since < DEBOUNCE)
            return;
        c->attached = true;
        c->reset_at = NH_NEVER;
        if (!c->wish)
            flags(p, 0);
        drain(p, c, false, 0);
        show(p, c);
        return;
    }
    if (c->unwatched != NH_NEVER) {
        if (now < c->unwatched)
            return;
        c->unwatched = NH_NEVER;
    }
    double least = high ? c->volts * PD_LEAST : USB_LEAST, most = c->volts * (high ? PD_MOST : USB_MOST);
    if (volts >= least && volts <= most)
        return;
    nh_note(p, "VBUS is at %.1f V where %.0f V were agreed: the way is shut", volts, c->volts);
    detach(p, c);
    c->sink.count = c->sink.place = 0;
    sink_go(p, c, &c->sink, SINK_LISTENS, NH_NEVER);
    c->reset_at = now + PATIENCE;
}

static void usbpd_heard(nh_part *p, void *state, unsigned kind, const uint32_t *objects, unsigned count) {
    chip *c = state;
    if (kind == USBPD_SOURCE)
        c->reset_at = NH_NEVER;
    if (kind == USBPD_GET_SINK) {
        uint32_t wishes[3];
        unsigned n = (unsigned)nh_param(p, PARAM_WISHES);
        n = n < 1 ? 1 : n > 3 ? 3 : n;
        for (unsigned i = 0; i < n; i++)
            wishes[i] = usbpd_offer(wish_volts(p, i + 1), wish_amps(p, i + 1));
        usbpd_say(p, &c->sink.line, USBPD_SINK, wishes, n);
        return;
    }
    sink_heard(p, state, &c->sink, kind, objects, count);
}
static void usbpd_sent(nh_part *p, void *state, unsigned kind) {
    sink_sent(p, &((chip *)state)->sink, kind);
}
static void usbpd_lost(nh_part *p, void *state, unsigned kind) {
    sink_lost(p, state, &((chip *)state)->sink, kind);
}
static void usbpd_reset(nh_part *p, void *state) {
    chip *c = state;
    detach(p, c);
    sink_reset(p, state, &c->sink);
}

/* It speaks only once it is attached. */
static bool speaks(const chip *c) {
    return c->runs && c->recovers == NH_NEVER && (c->attached || c->sink.phase != SINK_ALONE);
}

static void next_wake(nh_part *p, const chip *c) {
    nh_time t = speaks(c) ? sink_due(&c->sink) : NH_NEVER;
    nh_wake_at(p, c->look < t ? c->look : t);
}

static void stop(nh_part *p, chip *c) {
    *c = (chip){.look = NH_NEVER, .drained = NH_NEVER, .recovers = NH_NEVER, .reset_at = NH_NEVER, .volts = 5};
    c->unwatched = NH_NEVER;
    drain(p, c, false, 0);
    show(p, c);
    flags(p, 0);
    nh_drive(p, PIN_GPIO, NH_Z);
    usbpd_hold(p, &c->sink.line, USBPD_OFF_OHMS, 0);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    stop(p, c);
    /* The pins for an empty battery hold the wire until the memory has been read. */
    nh_tune(p, ELEM_RD1_CLOSED, 0);
    nh_tune(p, ELEM_RD2_CLOSED, 0);
    nh_tune(p, ELEM_DB1_CLOSED, 1);
    nh_tune(p, ELEM_DB2_CLOSED, 1);
    if (on && !nh_level(p, PIN_RESET))
        c->look = nh_now(p) + LOAD_TIME;
    next_wake(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (!c->runs && nh_now(p) >= c->look) {
        c->runs = true;
        begin(p, c);
    }
    if (speaks(c))
        sink_wake(p, state, &c->sink, PATIENCE);
    if (nh_now(p) >= c->look)
        look(p, c);
    next_wake(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_RESET) {
        stop(p, c);
        terminate(p, false);
        if (!high)
            c->look = nh_now(p) + LOAD_TIME;
    } else if (c->runs) {
        usbpd_edge(p, state, &c->sink.line, pin);
    }
    next_wake(p, c);
}

const nh_model stusb4500 = {
    .name = "stusb4500",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
