/* Hynetek HUSB238, after the datasheet, revision 2.5, and the register information, revision 1.1. What
 * it does on the CC wire is in model/usbpd/sink.h.
 *
 * This is the variant 002: a charger that lacks the wanted voltage or current is asked for the next
 * lower one, and the gate opens as soon as there is a supply.
 * It looks at VIN every 2 ms, so a voltage too high shuts the gate later than the 50 us of the maker.
 * Left out: the other charging protocols on D+ and D-, after which the bits for the current at 5 V would
 * say more, the thermal protection, and the chip in the cable, which this variant does not play. */
#include "nh_model.h"

#include "model/regmap/regmap.h"
#include "model/usbpd/sink.h"

enum { STATUS0 = 0, STATUS1 = 1, OFFERS = 2, SELECT = 8, COMMAND = 9 };
enum { ATTACHED = 0x40, WIRE_2 = 0x80, PLAIN_5V = 0x04, DETECTED = 0x80 };
enum { SUCCESS = 1, INVALID = 3, FAILED = 5 };              /* PD_RESPONSE */
enum { GO_REQUEST = 0x01, GO_ASK = 0x04, GO_RESET = 0x10 }; /* COMMAND_FUNC */

/* The voltages it knows, the codes that choose them, and the codes of currents, in amperes. */
static const double VOLTS[] = {5, 9, 12, 15, 18, 20};
static const uint8_t CHOICES[] = {1, 2, 3, 8, 9, 10};
static const double AMPS[] = {0.5, 0.7, 1, 1.25, 1.5, 1.75, 2, 2.25, 2.5, 2.75, 3, 3.25, 3.5, 4, 4.5, 5};
enum { KINDS = sizeof VOLTS / sizeof VOLTS[0], CODES = sizeof AMPS / sizeof AMPS[0] };

/* Tables 6 and 7. 100 uA flow out of both pins; the bounds lie halfway between two resistors, an
 * estimate. Above the last one the pin counts as open. */
typedef struct setting {
    double ohms, value;
} setting;
static const setting VSET[] = {{0, 5}, {6040, 9}, {10e3, 12}, {14e3, 15}, {17.8e3, 18}, {24e3, 20}};
static const setting ISET[] = {{0, 1.25},     {4530, 1.5},    {7500, 1.75}, {10.5e3, 2}, {13.7e3, 2.25},
                               {16.5e3, 2.5}, {19.6e3, 2.75}, {22.6e3, 3},  {28e3, 3.25}};
#define SET_AMPS 100e-6

#define RUN_AMPS 3.1e-3
#define LOOK_AGAIN (2 * NH_MS)  /* tDB_VSET */
#define PATIENCE (1500 * NH_MS) /* before it tries the other protocols */
#define SURGE 1.2               /* VVIN_OV */
#define DISCHARGE (100 * NH_MS) /* an estimate */

typedef struct chip {
    regmap map;
    sink sink;
    nh_time look, closed_until;
    double volts, amps; /* wanted, by the two resistors */
    uint8_t choice;     /* 1 more than the place in VOLTS that the bus has chosen; 0: the resistors have the say */
} chip;

static double chosen(double volts, const setting *table, unsigned count) {
    double ohms = volts / SET_AMPS;
    unsigned i = 0;
    while (i + 1 < count && ohms > (table[i].ohms + table[i + 1].ohms) / 2)
        i++;
    return table[i].value;
}

/* The highest code that is not more than there is. */
static unsigned amps_code(double amps) {
    unsigned code = 0;
    while (code + 1 < CODES && AMPS[code + 1] <= amps + 0.005)
        code++;
    return code;
}

static bool same(double a, double b) {
    return a - b < 0.01 && b - a < 0.01;
}

/* The highest that has not more volts and not less amperes than wanted; if there is none, 5 V. */
static unsigned sink_choose(nh_part *p, void *state, const sink *s, double *amps) {
    const chip *c = state;
    unsigned best = 1;
    double most = 0;
    (void)p;
    *amps = c->amps;
    for (unsigned i = 0; i < s->count; i++) {
        double volts = usbpd_volts(s->offers[i]), has = usbpd_amps(s->offers[i]);
        if (!usbpd_fixed(s->offers[i]))
            continue;
        if (c->choice) {
            if (!same(volts, VOLTS[c->choice - 1]))
                continue;
            *amps = has;
            return i + 1;
        }
        if (volts <= c->volts + 0.01 && has >= c->amps - 0.005 && volts > most) {
            most = volts;
            best = i + 1;
        }
    }
    return best;
}

static void respond(nh_part *p, chip *c, unsigned response) {
    regmap_set(p, &c->map, STATUS1, (regmap_get(p, &c->map, STATUS1) & ~(uint64_t)0x38) | response << 3);
}

static void sink_changed(nh_part *p, void *state) {
    chip *c = state;
    const sink *s = &c->sink;
    unsigned response = regmap_get(p, &c->map, STATUS1) & 0x38, status = 0;
    if (s->phase != SINK_ALONE)
        status = ATTACHED | (s->line.wire ? WIRE_2 : 0);
    if (s->phase == SINK_PLAIN)
        status |= PLAIN_5V;
    regmap_set(p, &c->map, STATUS1, status | response);

    for (unsigned k = 0; k < KINDS; k++) {
        unsigned value = 0;
        for (unsigned i = 0; i < s->count; i++)
            if (usbpd_fixed(s->offers[i]) && same(usbpd_volts(s->offers[i]), VOLTS[k]))
                value = DETECTED | amps_code(usbpd_amps(s->offers[i]));
        regmap_set(p, &c->map, OFFERS + k, value);
    }
    /* While it changes from one to the next the old contract stands. */
    unsigned contract = 0;
    for (unsigned k = 0; k < KINDS && s->place; k++)
        if (same(sink_volts(s), VOLTS[k]))
            contract = (k + 1) << 4 | amps_code(s->amps);
    regmap_set(p, &c->map, STATUS0, contract);
    if (s->phase == SINK_HAS)
        respond(p, c, s->refused ? INVALID : SUCCESS);
}

/* ---------------------------------------------------------------- protection */

static void gate(nh_part *p, bool open) {
    nh_drive(p, PIN_GATE, open ? NH_LOW : NH_Z);
    nh_tune(p, ELEM_BLEED_CLOSED, !open);
}

/* Rd goes as well, so that the charger takes the voltage away. */
static void look(nh_part *p, chip *c) {
    nh_time now = nh_now(p);
    double volts = chosen(nh_volts(p, PIN_VSET), VSET, sizeof VSET / sizeof VSET[0]);
    double amps = chosen(nh_volts(p, PIN_ISET), ISET, sizeof ISET / sizeof ISET[0]);
    c->look = now + LOOK_AGAIN;
    if (c->closed_until != NH_NEVER) {
        if (now < c->closed_until)
            return;
        c->closed_until = NH_NEVER;
        nh_tune(p, ELEM_RD1_OHMS, 5100);
        nh_tune(p, ELEM_RD2_OHMS, 5100);
        gate(p, true);
    }
    /* On the way down from a higher contract the capacitors still have more. */
    double limit = sink_volts(&c->sink);
    if (c->sink.next && c->sink.phase != SINK_HAS && usbpd_volts(c->sink.offers[c->sink.next - 1]) > limit)
        limit = usbpd_volts(c->sink.offers[c->sink.next - 1]);
    bool settled = c->sink.phase != SINK_ALONE && c->sink.phase != SINK_LISTENS;
    if (settled && nh_volts(p, PIN_VIN) > SURGE * limit) {
        nh_note(p, "%.1f V at VIN are more than 120 %% of the %.0f V it has asked for: the gate is shut",
                nh_volts(p, PIN_VIN), limit);
        nh_tune(p, ELEM_RD1_OHMS, 1e9);
        nh_tune(p, ELEM_RD2_OHMS, 1e9);
        gate(p, false);
        c->closed_until = now + DISCHARGE;
        return;
    }
    if (volts == c->volts && amps == c->amps)
        return;
    c->volts = volts;
    c->amps = amps;
    if (c->sink.phase == SINK_HAS && !c->choice)
        sink_ask(p, c, &c->sink);
}

static void next_wake(nh_part *p, const chip *c) {
    nh_time t = sink_due(&c->sink);
    nh_wake_at(p, c->look < t ? c->look : t);
}

static void usbpd_heard(nh_part *p, void *state, unsigned kind, const uint32_t *objects, unsigned count) {
    sink_heard(p, state, &((chip *)state)->sink, kind, objects, count);
}
static void usbpd_sent(nh_part *p, void *state, unsigned kind) {
    chip *c = state;
    sink_sent(p, &c->sink, kind);
    if (kind == USBPD_GET_SOURCE)
        respond(p, c, SUCCESS);
}
static void usbpd_lost(nh_part *p, void *state, unsigned kind) {
    chip *c = state;
    respond(p, c, FAILED);
    sink_lost(p, state, &c->sink, kind);
}
static void usbpd_reset(nh_part *p, void *state) {
    sink_reset(p, state, &((chip *)state)->sink);
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}
static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    (void)p, (void)state, (void)address, (void)value;
}

static void request(nh_part *p, chip *c) {
    unsigned code = (unsigned)regmap_get(p, &c->map, SELECT) >> 4, k = 0;
    while (k < KINDS && CHOICES[k] != code)
        k++;
    if (k == KINDS || c->sink.phase != SINK_HAS || !(regmap_get(p, &c->map, OFFERS + k) & DETECTED)) {
        respond(p, c, INVALID);
        return;
    }
    c->choice = (uint8_t)(k + 1);
    respond(p, c, 0);
    sink_ask(p, c, &c->sink);
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address != COMMAND)
        return;
    if ((value & 0x1f) == GO_REQUEST)
        request(p, c);
    else if ((value & 0x1f) == GO_ASK && c->sink.phase == SINK_HAS)
        usbpd_say(p, &c->sink.line, USBPD_GET_SOURCE, NULL, 0);
    else if ((value & 0x1f) == GO_RESET && c->sink.line.open)
        usbpd_hard_reset(p, &c->sink.line);
    else
        respond(p, c, INVALID);
    next_wake(p, c);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    regmap_reset(p, &c->map, STATUS0);
    nh_tune(p, ELEM_FROM_VSET_AMPS, SET_AMPS);
    nh_tune(p, ELEM_FROM_ISET_AMPS, SET_AMPS);
    nh_load(p, PIN_VIN, RUN_AMPS);
    gate(p, true);
    c->volts = 5;
    c->amps = AMPS[0];
    c->closed_until = NH_NEVER;
    c->look = nh_now(p) + LOOK_AGAIN;
    sink_power(p, state, &c->sink);
    next_wake(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (nh_now(p) >= c->look)
        look(p, c);
    sink_wake(p, state, &c->sink, PATIENCE);
    next_wake(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    (void)high;
    usbpd_edge(p, state, &c->sink.line, pin);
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

const nh_model husb238 = {
    .name = "husb238",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
