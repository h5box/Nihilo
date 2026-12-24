#include "fusb302b_drv.h"

enum {
    DEVICE_ID = 0x01,
    SWITCHES0,
    SWITCHES1,
    CONTROL0 = 0x06,
    CONTROL1,
    CONTROL2,
    CONTROL3,
    MASK = 0x0a,
    POWER,
    RESET,
    MASKA = 0x0e,
    MASKB,
    STATUS1A = 0x3d,
    INTERRUPTA,
    STATUS0 = 0x40,
    FIFO = 0x43
};
enum { VBUS_OK = 0x80, LEVEL = 0x03, RX_EMPTY = 0x20 };
enum { HARD_CAME = 0x01, SENT = 0x04, RETRY_FAILED = 0x10, TOGGLED = 0x40 };
enum { FLUSH_AND_TELL = 0x44, SINK_TOGGLE = 0x05, SEND_HARD = 0x47, RETRY = 0x07 };
/* Messages, control and data. */
enum { ACCEPT = 3, REJECT = 4, PS_READY = 6, GET_SINK = 8, WAIT = 12, SOFT_RESET = 13 };
enum { DATA = 0x20, SOURCE_OFFERS = DATA | 1, REQUEST = DATA | 2, SINK_NEEDS = DATA | 4 };

typedef enum phase { ALONE, SEEN, ATTACHED, ASKED, ACCEPTED, HAS } phase;

/* A charger offers again and again for some seconds; this long after a request it has to be ready. */
#define READY_MS 600

static int get(fusb302b *d, uint8_t reg, uint8_t *bytes, size_t n) {
    return hal_i2c_write_read(d->bus, d->address, &reg, 1, bytes, n);
}

static int set(fusb302b *d, uint8_t reg, uint8_t value) {
    const uint8_t bytes[] = {reg, value};
    return hal_i2c_write(d->bus, d->address, bytes, sizeof bytes);
}

static void enter(fusb302b *d, phase phase) {
    d->phase = (uint8_t)phase;
    d->since = hal_millis();
}

static void forget(fusb302b *d) {
    d->count = 0;
    d->id = 0;
    d->contract = d->next = (fusb302b_offer){0, 0};
}

/* The chip looks for a charger by itself. */
static int seek(fusb302b *d) {
    forget(d);
    d->basic = 0;
    enter(d, ALONE);
    int e = set(d, SWITCHES1, 0x20);
    if (!e)
        e = set(d, POWER, 0x07);
    if (!e)
        e = set(d, CONTROL2, 0x04);
    return e ? e : set(d, CONTROL2, SINK_TOGGLE);
}

int fusb302b_open(fusb302b *d, hal_i2c bus, uint8_t address) {
    uint8_t id;
    *d = (fusb302b){.bus = bus, .address = address, .wanted = {5000, 0}};
    int e = get(d, DEVICE_ID, &id, 1);
    if (e)
        return e;
    if (id >> 4 < 8)
        return HAL_EDATA;
    e = set(d, RESET, 1);
    if (!e)
        e = set(d, CONTROL0, 0x04);
    if (!e)
        e = set(d, CONTROL3, RETRY);
    /* INT_N tells of VBUS, a message, a hard reset, an answer or none, and a charger that has been found. */
    if (!e)
        e = set(d, MASK, 0x6f);
    if (!e)
        e = set(d, MASKA, 0xaa);
    if (!e)
        e = set(d, MASKB, 0x01);
    return e ? e : seek(d);
}

/* Header and objects, between the tokens that make a message of them. */
static int send(fusb302b *d, unsigned kind, const uint32_t *objects, unsigned count) {
    uint8_t bytes[1 + 5 + 2 + 4 * FUSB302B_OFFERS + 4] = {FIFO, 0x12, 0x12, 0x12, 0x13, (uint8_t)(0x82 + 4 * count)};
    unsigned header = (kind & 0x1f) | 1u << 6 | (unsigned)d->id << 9 | count << 12, n = 6;
    bytes[n++] = (uint8_t)header;
    bytes[n++] = (uint8_t)(header >> 8);
    for (unsigned i = 0; i < 4 * count; i++)
        bytes[n++] = (uint8_t)(objects[i / 4] >> 8 * (i % 4));
    bytes[n++] = 0xff;
    bytes[n++] = 0x14;
    bytes[n++] = 0xfe;
    bytes[n++] = 0xa1;
    int e = set(d, CONTROL0, FLUSH_AND_TELL);
    return e ? e : hal_i2c_write(d->bus, d->address, bytes, n);
}

static int ask(fusb302b *d) {
    unsigned best = 0;
    for (unsigned i = 1; i < d->count; i++)
        if (d->offers[i].millivolts <= d->wanted.millivolts && d->offers[i].milliamps >= d->wanted.milliamps &&
            d->offers[i].millivolts > d->offers[best].millivolts)
            best = i;
    d->next = d->offers[best];
    uint32_t steps = (uint32_t)d->next.milliamps / 10;
    /* Less than it needs: the charger is told. */
    uint32_t request =
        (best + 1) << 28 | (uint32_t)(d->next.milliamps < d->wanted.milliamps) << 26 | steps << 10 | steps;
    enter(d, ASKED);
    return send(d, REQUEST, &request, 1);
}

int fusb302b_want(fusb302b *d, int32_t millivolts, int32_t milliamps) {
    d->wanted = (fusb302b_offer){millivolts, milliamps};
    return d->phase == HAS ? ask(d) : HAL_OK;
}

static int heard(fusb302b *d, unsigned kind, const uint32_t *objects, unsigned count) {
    switch (kind) {
    case SOURCE_OFFERS:
        d->count = (uint8_t)count;
        for (unsigned i = 0; i < count; i++) {
            bool fixed = objects[i] >> 30 == 0;
            d->offers[i].millivolts = fixed ? (int32_t)(objects[i] >> 10 & 0x3ff) * 50 : 0;
            d->offers[i].milliamps = fixed ? (int32_t)(objects[i] & 0x3ff) * 10 : 0;
        }
        return ask(d);
    case ACCEPT:
        if (d->phase == ASKED)
            enter(d, ACCEPTED);
        return FUSB302B_NOTHING;
    case PS_READY:
        if (d->phase != ACCEPTED)
            return FUSB302B_NOTHING;
        d->contract = d->next;
        enter(d, HAS);
        return FUSB302B_AGREED;
    case REJECT:
    case WAIT:
        if (d->phase != ASKED)
            return FUSB302B_NOTHING;
        enter(d, d->contract.millivolts ? HAS : ATTACHED);
        return FUSB302B_REFUSED;
    case SOFT_RESET:
        d->id = 0;
        return send(d, ACCEPT, NULL, 0);
    case GET_SINK: {
        /* 5 V and what is wanted there. */
        uint32_t need = 100u << 10 | (uint32_t)d->wanted.milliamps / 10;
        return send(d, SINK_NEEDS, &need, 1);
    }
    default:
        return kind == 1 || kind == 2 || kind == 5 ? FUSB302B_NOTHING : send(d, REJECT, NULL, 0);
    }
}

/* Takes one message out of the FIFO. */
static int take(fusb302b *d) {
    uint8_t bytes[4 * FUSB302B_OFFERS + 4];
    uint32_t objects[FUSB302B_OFFERS] = {0};
    int e = get(d, FIFO, bytes, 3);
    if (e)
        return e;
    unsigned header = bytes[1] | (unsigned)bytes[2] << 8, count = header >> 12 & 7;
    e = get(d, FIFO, bytes, 4 * count + 4);
    if (e)
        return e;
    for (unsigned i = 0; i < 4 * count; i++)
        objects[i / 4] |= (uint32_t)bytes[i] << 8 * (i % 4);
    return heard(d, (header & 0x1f) | (count ? DATA : 0), objects, count);
}

/* The wire on which it speaks from now on, and what the charger's pull-up says. */
static int attach(fusb302b *d, uint8_t status) {
    static const int32_t BASIC[] = {0, 500, 1500, 3000};
    if (!(status & VBUS_OK) || !(status & LEVEL))
        return FUSB302B_NOTHING;
    d->basic = BASIC[status & LEVEL];
    int e = set(d, SWITCHES1, (uint8_t)(0x24 | (d->wire ? 2 : 1)));
    if (!e)
        e = set(d, POWER, 0x0f);
    if (e)
        return e;
    enter(d, ATTACHED);
    return FUSB302B_ATTACHED;
}

static int found(fusb302b *d, uint8_t interrupts) {
    uint8_t status;
    if (!(interrupts & TOGGLED))
        return FUSB302B_NOTHING;
    int e = get(d, STATUS1A, &status, 1);
    if (e)
        return e;
    d->wire = (status >> 3 & 7) == 6;
    e = set(d, CONTROL2, 0x04);
    if (!e)
        e = set(d, SWITCHES0, d->wire ? 0x0b : 0x07);
    if (!e)
        enter(d, SEEN);
    return e;
}

int fusb302b_run(fusb302b *d) {
    /* INTERRUPTA and B, STATUS0 and 1, INTERRUPT: to read them all lets INT_N go. */
    uint8_t all[5];
    int e = get(d, INTERRUPTA, all, sizeof all);
    if (e)
        return e;
    uint8_t interrupts = all[0];
    const uint8_t *status = &all[STATUS0 - INTERRUPTA];
    if (d->phase == ALONE)
        return found(d, interrupts);
    if (d->phase == SEEN) {
        /* The charger gives VBUS after 0.2 s at the latest. */
        e = attach(d, status[0]);
        return e || hal_millis() - d->since < 1000 ? e : seek(d);
    }
    if (interrupts & (SENT | RETRY_FAILED))
        d->id = (d->id + 1) & 7;
    if (interrupts & HARD_CAME) {
        forget(d);
        enter(d, ATTACHED);
        e = set(d, RESET, 2);
        return e ? e : FUSB302B_RESET;
    }
    if (!(status[0] & VBUS_OK)) {
        /* During a hard reset the charger takes VBUS away as well. */
        e = seek(d);
        return e ? e : FUSB302B_DETACHED;
    }
    if (!(status[1] & RX_EMPTY))
        return take(d);
    if ((d->phase == ASKED || d->phase == ACCEPTED) && hal_millis() - d->since > READY_MS) {
        forget(d);
        enter(d, ATTACHED);
        e = set(d, CONTROL3, SEND_HARD);
        return e ? e : FUSB302B_RESET;
    }
    return FUSB302B_NOTHING;
}
