/* FUSB302B, after its datasheet, Rev. 1.4. The CC wire itself is in model/usbpd/usbpd.h.
 *
 * Its comparators look every 100 us, and not while something is said on the wire: there the maker has the
 * firmware wait as well. Which end of the cable the toggling has found is known 1 ms after a change, an
 * estimate; the maker says nothing.
 * Left out: messages to the chip in the cable (SOP', SOP''), the sender of test patterns (BIST_MODE2),
 * AUTO_PRE, the slicer, a cable's chip alone on one wire while it toggles, and the heat that opens the
 * switch of VCONN. */
#include "nh_model.h"

#define REGMAP_NEXT 1
/* The FIFO is read and written again and again at one address. */
#define REGMAP_LAST 0x43
#define REGMAP_WRAP 0x43
#include "model/regmap/regmap.h"
#include "model/usbpd/usbpd.h"

enum {
    SWITCHES0 = 0x02,
    SWITCHES1,
    MEASURE,
    CONTROL0 = 0x06,
    CONTROL1,
    CONTROL2,
    CONTROL3,
    MASK,
    POWER,
    RESET,
    OCPREG,
    MASKA,
    MASKB,
    CONTROL4,
    STATUS0A = 0x3c,
    STATUS1A,
    INTERRUPTA,
    INTERRUPTB,
    STATUS0,
    STATUS1,
    INTERRUPT,
    FIFO,
};
enum { PDWN1 = 0x01, PDWN2 = 0x02, MEAS1 = 0x04, MEAS2 = 0x08, VCONN1 = 0x10, VCONN2 = 0x20, UP1 = 0x40, UP2 = 0x80 };
enum { TX1 = 0x01, TX2 = 0x02, AUTO_CRC = 0x04, DATA_ROLE = 0x10, REVISION = 0x60, POWER_ROLE = 0x80 };
enum { TX_START = 0x01, INT_MASK = 0x20, TX_FLUSH = 0x40, RX_FLUSH = 0x04 };
enum { TOGGLE = 0x01, WAKE_ENABLED = 0x08, RD_ONLY = 0x20 };
enum { AUTO_RETRY = 0x01, AUTO_SOFT = 0x08, AUTO_HARD = 0x10, TEST_MODE = 0x20, SEND_HARD = 0x40 };
enum { BANDGAP = 0x01, RECEIVER = 0x02, COMPARATORS = 0x04, OSCILLATOR = 0x08 };
/* INTERRUPT, and the same places in STATUS0. */
enum { LEVEL = 0x03, I_LEVEL = 0x01, COLLISION = 0x02, WAKES = 0x04, ALERT = 0x08, CRC = 0x10, COMP = 0x20 };
enum { ACTIVITY = 0x40, VBUS_OK = 0x80 };
/* INTERRUPTA, and STATUS0A. */
enum { HARD_CAME = 0x01, SOFT_CAME = 0x02, SENT = 0x04, HARD_SENT = 0x08, RETRY_FAILED = 0x10 };
enum { SOFT_FAILED = 0x20, TOGGLED = 0x40, OVERCURRENT = 0x80 };
/* STATUS1. */
enum { OCP = 0x01, TX_FULL = 0x04, TX_EMPTY = 0x08, RX_FULL = 0x10, RX_EMPTY = 0x20 };
/* Tokens. */
enum { SYNC1 = 0x12, SYNC2 = 0x13, RESET1 = 0x15, RESET2 = 0x16, PACKED = 0x80, JAM_CRC = 0xff };
enum { END = 0x14, TX_OFF = 0xfe, TX_ON = 0xa1, SOP = 0xe0 };

#define TX_BYTES 48
#define RX_BYTES 80

#define LOOK_AGAIN (100 * NH_US)
#define QUIET (20 * NH_US)     /* the wire carries no message */
#define PREAMBLE (213 * NH_US) /* 64 bits: so long the firmware may still write */
#define SINK_TIME (45 * NH_MS) /* tTOG1 */
#define SOURCE_TIME (30 * NH_MS)
#define SETTLE NH_MS
#define SOFT_START (1500 * NH_US) /* of VCONN */
#define VBUS_VOLTS 4.0
#define LEVEL_BACK 0.02
#define COMP_STEP 0.042
#define VBUS_STEP 0.42
#define WAKE_LOW 0.25
#define WAKE_HIGH 1.45
#define IDLE_AMPS 0.37e-6
#define TOGGLE_AMPS 25e-6
#define RUN_AMPS 40e-6

static const double LEVELS[] = {0.20, 0.66, 1.23};
static const double PULL[] = {0, 80e-6, 180e-6, 330e-6};

typedef enum turn { STILL, AS_SINK, AS_SOURCE, RESTS } turn;

typedef struct chip {
    regmap map;
    usbpd line;
    uint8_t tx[TX_BYTES], rx[RX_BYTES], txs, rxs;
    uint8_t turn, found;
    bool confirms, sends_hard, sends_soft, active, scolded;
    nh_time look, turn_until, turned, start_by, vconn_from;
} chip;

static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}

/* What has happened, and the pin that tells of it. */
static void tell(nh_part *p, chip *c, unsigned address, unsigned bits) {
    regmap_set(p, &c->map, address, get(p, c, address) | bits);
    bool any = (get(p, c, INTERRUPT) & ~get(p, c, MASK)) || (get(p, c, INTERRUPTA) & ~get(p, c, MASKA)) ||
               (get(p, c, INTERRUPTB) & ~get(p, c, MASKB));
    nh_drive(p, PIN_INT_N, any && !(get(p, c, CONTROL0) & INT_MASK) ? NH_LOW : NH_Z);
}

static void change(nh_part *p, chip *c, unsigned address, unsigned mask, unsigned value) {
    regmap_set(p, &c->map, address, (get(p, c, address) & ~mask) | (value & mask));
}

static void fifos(nh_part *p, chip *c) {
    unsigned state = (c->txs ? c->txs >= TX_BYTES ? TX_FULL : 0u : TX_EMPTY) |
                     (c->rxs ? c->rxs >= RX_BYTES ? RX_FULL : 0u : RX_EMPTY);
    bool full = state & (TX_FULL | RX_FULL);
    if (full && !(get(p, c, STATUS0) & ALERT))
        tell(p, c, INTERRUPT, ALERT);
    change(p, c, STATUS0, ALERT, full ? ALERT : 0);
    change(p, c, STATUS1, TX_FULL | TX_EMPTY | RX_FULL | RX_EMPTY, state);
}

static void scold(nh_part *p, chip *c, const char *what) {
    if (!c->scolded)
        nh_fault(p, "%s", what);
    c->scolded = true;
}

/* ------------------------------------------------------------- pulls and wires */

static void apply(nh_part *p, chip *c) {
    unsigned s = get(p, c, SWITCHES0), power = get(p, c, POWER), current = get(p, c, CONTROL0) >> 2 & 3;
    unsigned pulls = s;
    if (c->turn == AS_SINK)
        pulls = PDWN1 | PDWN2;
    else if (c->turn == AS_SOURCE)
        pulls = UP1 | UP2;
    else if (c->turn == RESTS)
        pulls = 0;
    nh_tune(p, ELEM_RD1_CLOSED, pulls & PDWN1 ? 1 : 0);
    nh_tune(p, ELEM_RD2_CLOSED, pulls & PDWN2 ? 1 : 0);
    nh_tune(p, ELEM_IP1_AMPS, pulls & UP1 ? PULL[current] : 0);
    nh_tune(p, ELEM_IP2_AMPS, pulls & UP2 ? PULL[current] : 0);
    bool over = get(p, c, STATUS1) & OCP;
    nh_tune(p, ELEM_VC1_CLOSED, s & VCONN1 && !over ? 1 : 0);
    nh_tune(p, ELEM_VC2_CLOSED, s & VCONN2 && !over ? 1 : 0);
    nh_tune(p, ELEM_SELF_AMPS, c->turn != STILL ? TOGGLE_AMPS : power & ~(unsigned)BANDGAP ? RUN_AMPS : IDLE_AMPS);

    unsigned wires = s & (MEAS1 | MEAS2), wire = wires == MEAS2;
    bool hears = power & RECEIVER && (wires == MEAS1 || wires == MEAS2) && c->turn == STILL;
    if (c->line.open && (!hears || c->line.wire != wire))
        usbpd_close(p, &c->line);
    if (hears && !c->line.open)
        usbpd_open(&c->line, false, wire);
    c->line.source = get(p, c, SWITCHES1) & POWER_ROLE;
}

static bool busy(nh_part *p, const chip *c) {
    return c->line.open && (c->line.sending || (c->line.edge && nh_now(p) - c->line.edge < QUIET));
}

/* What the comparators say. */
static void compare(nh_part *p, chip *c) {
    unsigned s = get(p, c, SWITCHES0), measure = get(p, c, MEASURE), before = get(p, c, STATUS0), now = 0;
    bool one = s & MEAS1, on_vbus = measure & 0x40;
    if (nh_volts(p, PIN_VBUS) > VBUS_VOLTS)
        now |= VBUS_OK;
    if (one != !!(s & MEAS2) || on_vbus) {
        double cc = nh_volts(p, one ? PIN_CC1 : PIN_CC2), volts = on_vbus ? nh_volts(p, PIN_VBUS) : cc;
        if (volts > ((measure & 0x3f) + 1) * (on_vbus ? VBUS_STEP : COMP_STEP))
            now |= COMP;
        unsigned level = 0;
        while (!on_vbus && level < 3 && cc > LEVELS[level] - ((before & LEVEL) > level ? LEVEL_BACK : 0))
            level++;
        now |= level;
    }
    unsigned differ = before ^ now;
    change(p, c, STATUS0, VBUS_OK | COMP | LEVEL, now);
    if (differ & (VBUS_OK | COMP | LEVEL))
        tell(p, c, INTERRUPT, (differ & (VBUS_OK | COMP)) | (differ & LEVEL ? I_LEVEL : 0));
}

static void watch_cable(nh_part *p, chip *c) {
    unsigned s = get(p, c, SWITCHES0) & (VCONN1 | VCONN2), limit = get(p, c, OCPREG);
    if (!s || get(p, c, STATUS1) & OCP || nh_now(p) - c->vconn_from < SOFT_START)
        return;
    double most = ((limit & 7) + 1) / 8.0 * (limit & 8 ? 0.8 : 0.08);
    double amps = nh_amps(p, s & VCONN1 ? ELEMENT_VC1 : ELEMENT_VC2);
    if (amps <= most)
        return;
    nh_note(p, "%.0f mA out of VCONN are more than %.0f mA: the switch opens", amps * 1e3, most * 1e3);
    change(p, c, STATUS1, OCP, OCP);
    tell(p, c, INTERRUPTA, OVERCURRENT);
    apply(p, c);
}

/* --------------------------------------------------------- being one or the other */

static void turn_to(nh_part *p, chip *c, turn turn, nh_time last) {
    c->turn = turn;
    c->turned = nh_now(p);
    c->turn_until = nh_now(p) + last;
    apply(p, c);
}

static void settle_as(nh_part *p, chip *c, unsigned found) {
    c->found = (uint8_t)found;
    change(p, c, STATUS1A, 0x38, found << 3);
    tell(p, c, INTERRUPTA, TOGGLED);
}

/* At a source: 0 open, 1 a device, 2 a chip in the cable. */
static unsigned pulled(double volts, unsigned current) {
    static const double RA[] = {0.2, 0.2, 0.4, 0.8}, OPEN[] = {1.6, 1.6, 1.6, 2.6};
    return volts > OPEN[current] ? 0 : volts > RA[current] ? 1 : 2;
}

static void toggle(nh_part *p, chip *c) {
    unsigned control = get(p, c, CONTROL2), mode = control >> 1 & 3, current = get(p, c, CONTROL0) >> 2 & 3;
    if (!(control & TOGGLE) || !mode || c->found)
        return;
    double one = nh_volts(p, PIN_CC1), two = nh_volts(p, PIN_CC2);
    if (nh_now(p) - c->turned >= SETTLE && c->turn == AS_SINK && (one > LEVELS[0] || two > LEVELS[0])) {
        settle_as(p, c, one > two ? 5 : 6);
        return;
    }
    if (nh_now(p) - c->turned >= SETTLE && c->turn == AS_SOURCE) {
        unsigned a = pulled(one, current), b = pulled(two, current);
        if (a == 1 || b == 1) {
            settle_as(p, c, a == 1 ? 1 : 2);
            return;
        }
        if (a == 2 && b == 2 && (!(control & RD_ONLY) || get(p, c, CONTROL4) & 1)) {
            settle_as(p, c, 7);
            return;
        }
    }
    if (nh_now(p) < c->turn_until)
        return;
    static const int PAUSE[] = {0, 40, 80, 160};
    int pause = PAUSE[control >> 6];
    bool last = c->turn == AS_SOURCE || (c->turn == AS_SINK && mode == 2);
    if (last && pause)
        turn_to(p, c, RESTS, pause * NH_MS);
    else if (mode == 3 || (mode == 1 && c->turn == AS_SINK))
        turn_to(p, c, AS_SOURCE, SOURCE_TIME);
    else
        turn_to(p, c, AS_SINK, SINK_TIME);
}

/* ------------------------------------------------------------------- messages */

static void push(chip *c, const uint8_t *bytes, unsigned count) {
    for (unsigned i = 0; i < count; i++)
        c->rx[c->rxs++] = bytes[i];
}

/* A whole one, a GoodCRC as well: firmware has to take that out too. */
static bool receive(nh_part *p, chip *c) {
    unsigned count = c->line.nibbles / 2;
    static const uint8_t START = SOP;
    if (c->rxs + 1 + count > RX_BYTES)
        return false;
    push(c, &START, 1);
    push(c, c->line.bytes, count);
    change(p, c, STATUS1A, 1, 1);
    change(p, c, STATUS0, CRC, CRC);
    tell(p, c, INTERRUPT, CRC);
    fifos(p, c);
    return true;
}

static void usbpd_heard(nh_part *p, void *state, unsigned kind, const uint32_t *objects, unsigned count) {
    chip *c = state;
    unsigned s = get(p, c, SWITCHES1), header = c->line.bytes[0] | (unsigned)c->line.bytes[1] << 8;
    (void)objects, (void)count;
    /* Whether it has come twice is for the firmware to see. */
    c->line.other_id = -1;
    bool kept = get(p, c, CONTROL3) & TEST_MODE || receive(p, c);
    if (!(s & AUTO_CRC) || !(s & (TX1 | TX2)) || !kept) {
        c->line.answer_at = NH_NEVER;
        return;
    }
    c->line.answer = (uint16_t)(USBPD_GOOD_CRC | (s & DATA_ROLE ? 0x20u : 0) | (s & REVISION) << 1 |
                                (s & POWER_ROLE ? 0x100u : 0) | (header & 0x0e00));
    c->confirms = true;
    if (kind == USBPD_SOFT_RESET) {
        change(p, c, STATUS0A, SOFT_CAME, SOFT_CAME);
        tell(p, c, INTERRUPTA, SOFT_CAME);
    }
}

static void usbpd_sent(nh_part *p, void *state, unsigned kind) {
    chip *c = state;
    (void)kind;
    c->sends_soft = false;
    receive(p, c);
    tell(p, c, INTERRUPTA, SENT);
}

static void send_hard(nh_part *p, chip *c) {
    if (!c->line.open) {
        scold(p, c, "it is told to send while its receiver is off or listens to neither CC1 nor CC2");
        return;
    }
    c->start_by = NH_NEVER;
    c->sends_hard = true;
    usbpd_hard_reset(p, &c->line);
}

static void usbpd_lost(nh_part *p, void *state, unsigned kind) {
    chip *c = state;
    unsigned control = get(p, c, CONTROL3);
    (void)kind;
    if (!c->sends_soft) {
        change(p, c, STATUS0A, RETRY_FAILED, RETRY_FAILED);
        tell(p, c, INTERRUPTA, RETRY_FAILED);
        if (control & AUTO_SOFT) {
            unsigned s = get(p, c, SWITCHES1);
            c->sends_soft = true;
            c->line.id = 0;
            c->line.header = (uint16_t)(USBPD_SOFT_RESET | (s & DATA_ROLE ? 0x20u : 0) | (s & REVISION) << 1 |
                                        (s & POWER_ROLE ? 0x100u : 0));
            usbpd_say(p, &c->line, USBPD_SOFT_RESET, NULL, 0);
            c->line.retries = control & AUTO_RETRY ? control >> 1 & 3 : 0;
        }
        return;
    }
    c->sends_soft = false;
    change(p, c, STATUS0A, SOFT_FAILED, SOFT_FAILED);
    tell(p, c, INTERRUPTA, SOFT_FAILED);
    if (control & AUTO_HARD)
        send_hard(p, c);
}

static void usbpd_reset(nh_part *p, void *state) {
    chip *c = state;
    c->confirms = false;
    change(p, c, STATUS0A, HARD_CAME, HARD_CAME);
    tell(p, c, INTERRUPTA, HARD_CAME);
}

/* Takes one message out of what the firmware has written: 0 if it is not whole yet. */
static unsigned take(nh_part *p, chip *c, uint8_t *bytes) {
    static const uint8_t START[] = {SYNC1, SYNC1, SYNC1, SYNC2}, STOP[] = {RESET1, RESET1, RESET1, RESET2};
    bool start = c->txs >= 4, stop = start;
    for (unsigned i = 0; i < 4 && start | stop; i++) {
        start = start && c->tx[i] == START[i];
        stop = stop && c->tx[i] == STOP[i];
    }
    unsigned count = c->txs > 4 ? c->tx[4] & 0x1f : 0, end = 5 + count;
    if (stop) {
        c->txs = 0;
        send_hard(p, c);
        return 0;
    }
    if (!start || c->txs < end + 3u)
        return 0;
    for (unsigned i = 0; i < count; i++)
        bytes[i] = c->tx[5 + i];
    unsigned objects = count >= 2 ? bytes[1] >> 4 & 7 : 0;
    if (c->tx[4] >> 5 != PACKED >> 5 || count != 2 + 4 * objects || c->tx[end] != JAM_CRC || c->tx[end + 1] != END ||
        c->tx[end + 2] != TX_OFF)
        return 0;
    c->txs = (uint8_t)(c->txs - (end + 3));
    for (unsigned i = 0; i < c->txs; i++)
        c->tx[i] = c->tx[end + 3 + i];
    return count;
}

static void send(nh_part *p, chip *c) {
    uint8_t bytes[2 + 4 * USBPD_OBJECTS];
    unsigned count = take(p, c, bytes), s = get(p, c, SWITCHES1), control = get(p, c, CONTROL3);
    if (!count) {
        if (nh_now(p) < c->start_by || c->start_by == NH_NEVER)
            return;
        c->start_by = NH_NEVER;
        c->txs = 0;
        fifos(p, c);
        scold(p, c, "what is in its transmit FIFO is no whole message after SOP: nothing is sent");
        return;
    }
    c->start_by = NH_NEVER;
    fifos(p, c);
    if (!c->line.open || !(s & (c->line.wire ? TX2 : TX1)) || (get(p, c, POWER) & 15) != 15) {
        scold(p, c, "it is told to send, but not all of POWER is on, or TXCC and MEAS_CC name no common wire");
        return;
    }
    change(p, c, STATUS0A, SOFT_FAILED | RETRY_FAILED, 0);
    if (busy(p, c) || c->line.answer_at != NH_NEVER) {
        tell(p, c, INTERRUPT, COLLISION);
        return;
    }
    unsigned header = bytes[0] | (unsigned)bytes[1] << 8, objects = header >> 12 & 7;
    uint32_t values[USBPD_OBJECTS] = {0};
    for (unsigned i = 0; i < 4 * objects; i++)
        values[i / 4] |= (uint32_t)bytes[2 + i] << 8 * (i % 4);
    usbpd_say(p, &c->line, (header & 0x1f) | (objects ? USBPD_DATA : 0), values, objects);
    c->line.header = (uint16_t)header;
    c->line.id = header >> 9 & 7;
    c->line.retries = control & AUTO_RETRY ? control >> 1 & 3 : 0;
    c->line.say_at = nh_now(p);
}

/* -------------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    chip *c = state;
    if (address == FIFO)
        regmap_set(p, &c->map, FIFO, c->rxs ? c->rx[0] : 0);
}

static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    (void)value;
    if (address == FIFO && c->rxs) {
        c->rxs--;
        for (unsigned i = 0; i < c->rxs; i++)
            c->rx[i] = c->rx[i + 1];
        fifos(p, c);
    }
    tell(p, c, INTERRUPT, 0);
}

static void next_wake(nh_part *p, const chip *c) {
    const nh_time times[] = {c->look, c->start_by};
    nh_time t = usbpd_due(&c->line);
    for (unsigned i = 0; i < sizeof times / sizeof times[0]; i++)
        if (times[i] < t)
            t = times[i];
    nh_wake_at(p, t);
}

static bool looks(nh_part *p, const chip *c) {
    unsigned power = get(p, c, POWER), control = get(p, c, CONTROL2);
    return power & COMPARATORS || (power & BANDGAP && control & (TOGGLE | WAKE_ENABLED)) ||
           get(p, c, SWITCHES0) & (VCONN1 | VCONN2) || c->active;
}

static void begin(nh_part *p, chip *c) {
    *c = (chip){.look = NH_NEVER, .start_by = NH_NEVER};
    regmap_reset(p, &c->map, 1);
    fifos(p, c);
    tell(p, c, INTERRUPT, 0);
    apply(p, c);
}

static void start(nh_part *p, chip *c) {
    c->start_by = nh_now(p) + PREAMBLE;
    send(p, c);
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    switch (address) {
    case FIFO:
        if (value == TX_ON) {
            start(p, c);
        } else if (c->txs < TX_BYTES) {
            c->tx[c->txs++] = (uint8_t)value;
            if (c->start_by != NH_NEVER)
                send(p, c);
        }
        fifos(p, c);
        break;
    case CONTROL0:
        if (value & TX_FLUSH)
            c->txs = 0;
        fifos(p, c);
        if (value & TX_START)
            start(p, c);
        break;
    case CONTROL1:
        if (value & RX_FLUSH)
            c->rxs = 0;
        fifos(p, c);
        break;
    case CONTROL2:
        c->found = 0;
        change(p, c, STATUS1A, 0x38, 0);
        if (value & TOGGLE && value >> 1 & 3)
            turn_to(p, c, (value >> 1 & 3) == 3 ? AS_SOURCE : AS_SINK, (value >> 1 & 3) == 3 ? SOURCE_TIME : SINK_TIME);
        else
            c->turn = STILL;
        break;
    case CONTROL3:
        if (value & SEND_HARD)
            send_hard(p, c);
        break;
    case SWITCHES0:
        c->vconn_from = nh_now(p);
        change(p, c, STATUS1, OCP, 0);
        break;
    case RESET:
        if (value & 1) {
            unsigned pointer = c->map.pointer;
            begin(p, c);
            c->map.pointer = pointer;
            c->map.addressed = 1;
        } else if (value & 2) {
            usbpd_close(p, &c->line);
            c->confirms = c->sends_hard = c->sends_soft = false;
            c->start_by = NH_NEVER;
            c->txs = c->rxs = 0;
            fifos(p, c);
        }
        break;
    default:
        break;
    }
    apply(p, c);
    tell(p, c, INTERRUPT, 0);
    c->look = looks(p, c) ? nh_now(p) + LOOK_AGAIN : NH_NEVER;
    next_wake(p, c);
}

/* -------------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    begin(p, state);
}

static void look(nh_part *p, chip *c) {
    unsigned power = get(p, c, POWER);
    if (!busy(p, c)) {
        if (c->active) {
            c->active = false;
            change(p, c, STATUS0, ACTIVITY, 0);
            tell(p, c, INTERRUPT, ACTIVITY);
        }
        if (power & COMPARATORS)
            compare(p, c);
        if (power & BANDGAP && get(p, c, CONTROL2) & WAKE_ENABLED) {
            double one = nh_volts(p, PIN_CC1), two = nh_volts(p, PIN_CC2);
            bool there = (one > WAKE_LOW && one < WAKE_HIGH) || (two > WAKE_LOW && two < WAKE_HIGH);
            if (there && !(get(p, c, STATUS0) & WAKES))
                tell(p, c, INTERRUPT, WAKES);
            change(p, c, STATUS0, WAKES, there ? WAKES : 0);
        }
    }
    if (power & BANDGAP)
        toggle(p, c);
    watch_cable(p, c);
    c->look = looks(p, c) ? nh_now(p) + LOOK_AGAIN : NH_NEVER;
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    usbpd_wake(p, state, &c->line);
    if (c->confirms && c->line.answer_at == NH_NEVER && !c->line.sending) {
        c->confirms = false;
        tell(p, c, INTERRUPTB, 1);
    }
    if (c->sends_hard && !c->line.sending) {
        c->sends_hard = false;
        tell(p, c, INTERRUPTA, HARD_SENT);
    }
    if (nh_now(p) >= c->start_by)
        send(p, c);
    if (nh_now(p) >= c->look)
        look(p, c);
    next_wake(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    (void)high;
    if (c->line.open && !c->line.sending && !c->active && pin == (c->line.wire ? PIN_CC2 : PIN_CC1)) {
        c->active = true;
        change(p, c, STATUS0, ACTIVITY | CRC, ACTIVITY);
        tell(p, c, INTERRUPT, ACTIVITY);
        if (c->look == NH_NEVER)
            c->look = nh_now(p) + LOOK_AGAIN;
    }
    usbpd_edge(p, state, &c->line, pin);
    next_wake(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    (void)port;
    return regmap_start(p, state, &((chip *)state)->map, read);
}
static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    return regmap_write(p, state, &((chip *)state)->map, byte);
}
static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return regmap_next(p, state, &((chip *)state)->map);
}
static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    regmap_stop(p, state, &((chip *)state)->map);
}

const nh_model fusb302b = {
    .name = "fusb302b",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
