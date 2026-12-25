/* Microchip MCP2515, after DS20001801J.
 *
 * It speaks bit by bit with firmware that moves the wires, and in bytes through a port. The runtime carries
 * whole frames and waits until the bus is free: no arbitration is lost, a frame that is destroyed leaves
 * nothing in a buffer, and what happens inside of one is not seen. */
#include "nh_model.h"
#include <math.h>
#include <string.h>

enum { BFPCTRL = 0x0c, TXRTSCTRL = 0x0d, CANSTAT = 0x0e, CANCTRL = 0x0f, TEC = 0x1c, REC = 0x1d };
enum { MASKS = 0x20, CNF3 = 0x28, CNF2 = 0x29, CNF1 = 0x2a, CANINTE = 0x2b, CANINTF = 0x2c, EFLG = 0x2d };
enum { TXB = 0x30, RXB = 0x60, SIDH = 1, SIDL = 2, EID8 = 3, EID0 = 4, DLC = 5, DATA = 6 };
enum { NORMAL, SLEEP, INSIDE, LISTEN, CONFIG }; /* modes */
enum { MERR = 0x80, WAK = 0x40, ERR = 0x20, TX0 = 4, RX0 = 1 };
enum { ABAT = 0x10, OSM = 8, CLKEN = 4 };
enum { ABTF = 0x40, TXERR = 0x10, TXREQ = 8 };
enum { OVER1 = 0x80, OVER0 = 0x40, TXBO = 0x20, TXEP = 0x10, RXEP = 8, TXWAR = 4, RXWAR = 2, EWARN = 1 };
enum { REMOTE = 8, BUKT = 4, EXTENDED = 8, EVERYTHING = 0x60 };
enum { BUFFERS = 3, NONE = -1 };

enum { CLOCKED, LOOPED, REJOINED, MISSED, EVENT_COUNT };

static const int request_pins[BUFFERS] = {PIN_TX0RTS, PIN_TX1RTS, PIN_TX2RTS};

typedef struct chip {
    nh_time due[EVENT_COUNT];
    nh_time rose, period; /* of the clock at OSC1, when it comes edge by edge */
    nh_time last;         /* byte on SPI */
    double hertz;         /* at OSC1 */
    nh_msg flying;
    uint8_t r[128]; /* what is written and what frames bring; the rest is worked out when it is read */
    int16_t tec, rec;
    uint8_t mode;
    int8_t sending; /* a buffer */
    uint8_t stale;  /* frames on the wire from before a reset */
    bool fed;       /* a clock comes in at OSC1 */
    bool up;        /* 128 periods of the clock have passed since the last reset */
    bool runs, off; /* the clock; bus off */
    bool noted;     /* that it went off */
    bool reset, filtered;
    bool told_reset, told_busy, told_speed, told_left, told_filters, told_early;
    /* a transfer */
    uint8_t in, out, bits, at, command, address, mask, taken;
    bool talks;
} chip;

/* ------------------------------------------------------------------- time */

static uint32_t bit_length(const chip *c) {
    uint32_t ps1 = (c->r[CNF2] >> 3 & 7u) + 1, prop = (c->r[CNF2] & 7u) + 1;
    uint32_t ps2 = c->r[CNF2] & 0x80 ? (c->r[CNF3] & 7u) + 1 : ps1 > 2 ? ps1 : 2;
    uint32_t quanta = 1 + prop + ps1 + ps2, periods = 2 * ((c->r[CNF1] & 63u) + 1) * quanta;
    return c->hertz > 0 ? (uint32_t)(periods / c->hertz * 1e12 + 0.5) : 0;
}

static void check_times(nh_part *p, const chip *c) {
    int ps1 = (c->r[CNF2] >> 3 & 7) + 1, prop = (c->r[CNF2] & 7) + 1, jump = (c->r[CNF1] >> 6) + 1;
    int ps2 = c->r[CNF2] & 0x80 ? (c->r[CNF3] & 7) + 1 : ps1 > 2 ? ps1 : 2;
    if (ps2 < 2 || prop + ps1 < ps2 || ps2 <= jump)
        nh_fault(p,
                 "of a bit %d quanta lie before its sample and %d after it, with jumps of %d: at least two, "
                 "no more than before and more than a jump have to follow the sample",
                 1 + prop + ps1, ps2, jump);
    if (bit_length(c) < 999000)
        nh_fault(p, "a bit has %.0f ns: the chip goes up to 1 Mbit/s", bit_length(c) / 1e3);
}

static void ask(nh_part *p, const chip *c) {
    nh_time t = NH_NEVER;
    for (int i = 0; i < EVENT_COUNT; i++)
        if (c->due[i] < t)
            t = c->due[i];
    nh_wake_at(p, t);
}
static void at(nh_part *p, chip *c, int event, nh_time after) {
    c->due[event] = nh_now(p) + after;
    ask(p, c);
}

/* ------------------------------------------------------------------ flags */

static uint8_t errors(const chip *c) {
    uint8_t v = (uint8_t)((c->off ? TXBO : 0) | (c->tec > 127 ? TXEP : 0) | (c->rec > 127 ? RXEP : 0) |
                          (c->tec > 95 ? TXWAR : 0) | (c->rec > 95 ? RXWAR : 0));
    return v ? v | EWARN : 0;
}

static uint8_t status(const chip *c) {
    static const uint8_t order[7] = {ERR, WAK, TX0, TX0 << 1, TX0 << 2, RX0, RX0 << 1};
    uint8_t on = c->r[CANINTE] & c->r[CANINTF], code = 0;
    for (int i = 6; i >= 0; i--)
        code = on & order[i] ? (uint8_t)(i + 1) : code;
    return (uint8_t)(c->mode << 5 | code << 1);
}

static void show(nh_part *p, const chip *c) {
    static const int full[2] = {PIN_RX0BF, PIN_RX1BF};
    nh_drive(p, PIN_INT, c->r[CANINTE] & c->r[CANINTF] ? NH_LOW : NH_HIGH);
    for (int i = 0; i < 2; i++) {
        uint8_t v = c->r[BFPCTRL] >> i;
        bool high = v & 1 ? !(c->r[CANINTF] >> i & 1) : v >> 4 & 1;
        nh_drive(p, full[i], !(v & 4) ? NH_Z : high ? NH_HIGH : NH_LOW);
    }
}

/* CLKOUT, and the supply: the document has only the most it takes, at 25 MHz and 5.5 V. */
static void feed(nh_part *p, const chip *c) {
    uint8_t v = c->r[CANCTRL];
    nh_load(p, PIN_VDD, c->runs ? 10e-3 : 5e-6);
    if (!(v & CLKEN))
        nh_drive(p, PIN_CLKOUT, NH_Z);
    else if (!c->runs || c->r[CNF3] & 0x80)
        nh_drive(p, PIN_CLKOUT, NH_LOW);
    else
        nh_pwm(p, PIN_CLKOUT, c->hertz / (1 << (v & 3)), 0.5);
}

/* ------------------------------------------------------------------- mode */

static bool passive(const chip *c) {
    return c->tec > 127 || c->rec > 127;
}

static void listen(nh_part *p, chip *c) {
    nh_msg as = {.bit_ps = bit_length(c)};
    bool waits = c->mode == SLEEP && c->r[CANINTE] & WAK;
    bool hears = as.bit_ps && !c->off && ((c->runs && (c->mode == NORMAL || c->mode == LISTEN)) || waits);
    as.flags = c->mode != NORMAL ? NH_SILENT : passive(c) ? NH_PASSIVE : 0;
    nh_listen(p, PORT_CAN, hears ? &as : NULL);
}

static void set_errors(nh_part *p, chip *c, int tec, int rec) {
    uint8_t before = errors(c);
    c->tec = (int16_t)(tec > 255 ? 255 : tec);
    c->rec = (int16_t)rec;
    if (tec > 255) {
        c->off = true;
        if (!c->noted)
            nh_note(p, "it has left the bus after more than 255 errors while sending: is its transceiver on, and "
                       "do all nodes use one bit rate?");
        c->noted = true;
        at(p, c, REJOINED, 128 * 11 * (nh_time)bit_length(c));
    }
    if (errors(c) != before)
        c->r[CANINTF] |= ERR;
    listen(p, c);
}

static void forget_errors(chip *c) {
    c->tec = c->rec = 0;
    c->off = false;
    c->due[REJOINED] = NH_NEVER;
}

static void enter(nh_part *p, chip *c, uint8_t mode) {
    if (c->mode == CONFIG && mode != SLEEP) {
        check_times(p, c);
        if (!c->filtered && !c->told_filters && (c->r[RXB] & c->r[RXB + 16] & EVERYTHING) != EVERYTHING) {
            c->told_filters = true;
            nh_fault(p, "the filters were never written: after power-on nobody knows whether they are for 11 or for 29 "
                        "bits");
        }
    }
    c->mode = mode;
    if (mode == CONFIG || mode == LISTEN)
        forget_errors(c);
    if (mode == SLEEP) {
        c->runs = false;
        c->due[CLOCKED] = NH_NEVER;
    }
    listen(p, c);
    feed(p, c);
}

/* The mode that is asked for, once nothing waits to be sent any more. */
static void settle(nh_part *p, chip *c) {
    uint8_t want = c->r[CANCTRL] >> 5;
    bool waits = c->sending != NONE;
    for (int i = 0; i < BUFFERS && (c->mode == NORMAL || c->mode == INSIDE); i++)
        waits = waits || c->r[TXB + 16 * i] & TXREQ;
    if (want <= CONFIG && want != c->mode && c->mode != SLEEP && c->runs && !waits)
        enter(p, c, want);
}

/* The clock counts 128 periods, before which a crystal may have to start. */
static void start_clock(nh_part *p, chip *c) {
    bool starts = !c->runs && !c->fed;
    c->runs = false;
    c->due[CLOCKED] = NH_NEVER;
    if (c->hertz > 0)
        at(p, c, CLOCKED,
           (nh_time)(128 / c->hertz * 1e12) + (!starts ? 0 : (nh_time)(nh_param(p, PARAM_STARTUP) * 1e12)));
    feed(p, c);
}

static void wake_up(nh_part *p, chip *c) {
    if (c->mode == SLEEP && !c->runs && c->due[CLOCKED] == NH_NEVER)
        start_clock(p, c);
}

static void defaults(nh_part *p, chip *c) {
    static const uint8_t cleared[] = {BFPCTRL, TXRTSCTRL, 0x20, 0x21, 0x22, 0x23, 0x24,    0x25,    0x26, 0x27, CNF3,
                                      CNF2,    CNF1,      0x30, 0x40, 0x50, 0x60, CANINTE, CANINTF, EFLG, 0x70};
    for (size_t i = 0; i < sizeof cleared; i++)
        c->r[cleared[i]] = 0;
    c->r[CANCTRL] = 0x87;
    forget_errors(c);
    if (c->sending != NONE && c->due[LOOPED] == NH_NEVER)
        c->stale++;
    c->sending = NONE;
    c->due[LOOPED] = NH_NEVER;
    c->reset = true;
    c->taken = 0;
    /* A clock that is still starting goes on with that. */
    if (c->runs || c->mode == SLEEP || c->up)
        start_clock(p, c);
    c->up = false;
    c->mode = CONFIG;
    listen(p, c);
    ask(p, c);
    feed(p, c);
    show(p, c);
}

/* ---------------------------------------------------------------- frames */

/* The number of the filter that fits, or NONE. */
static int filter_for(const chip *c, const nh_msg *m, const uint8_t *id) {
    static const uint8_t places[6] = {0x00, 0x04, 0x08, 0x10, 0x14, 0x18};
    uint8_t wide = m->flags & NH_EXTENDED ? EXTENDED : 0;
    for (int i = 0; i < 6; i++) {
        const uint8_t *f = c->r + places[i], *mask = c->r + MASKS + (i < 2 ? 0 : 4);
        if ((c->r[i < 2 ? RXB : RXB + 16] & EVERYTHING) == EVERYTHING)
            return i;
        /* Without 29 bits the lower ones are compared with the first two bytes of data. */
        const uint8_t low[2] = {wide || m->flags & NH_REMOTE || m->length < 1 ? id[2] : m->data[0],
                                wide || m->flags & NH_REMOTE || m->length < 2 ? id[3] : m->data[1]};
        if ((f[1] & EXTENDED) == wide && !((f[0] ^ id[0]) & mask[0]) &&
            !((f[1] ^ id[1]) & mask[1] & (wide ? 0xe3 : 0xe0)) && !((f[2] ^ low[0]) & mask[2]) &&
            !((f[3] ^ low[1]) & mask[3]))
            return i;
    }
    return NONE;
}

static void accept(chip *c, const nh_msg *m) {
    bool wide = m->flags & NH_EXTENDED, remote = m->flags & NH_REMOTE;
    uint32_t sid = wide ? m->id >> 18 : m->id, eid = wide ? m->id & 0x3ffff : 0;
    const uint8_t id[4] = {(uint8_t)(sid >> 3),
                           (uint8_t)(sid << 5 | (wide ? EXTENDED : 0) | (remote && !wide ? 0x10 : 0) | eid >> 16),
                           (uint8_t)(eid >> 8), (uint8_t)eid};
    /* While it only listens it takes all. */
    int hit = c->mode == LISTEN ? 0 : filter_for(c, m, id);
    if (hit == NONE)
        return;
    int to = hit < 2 ? 0 : 1;
    if (!to && c->r[CANINTF] & RX0 && c->r[RXB] & BUKT)
        to = 1;
    if (c->r[CANINTF] >> to & 1) {
        c->r[EFLG] |= to ? OVER1 : OVER0;
        c->r[CANINTF] |= ERR;
        return;
    }
    uint8_t *b = c->r + RXB + 16 * to;
    b[0] = (uint8_t)((b[0] & (to ? EVERYTHING : EVERYTHING | BUKT)) | (remote ? REMOTE : 0) | hit);
    memcpy(b + SIDH, id, 4);
    b[DLC] = (uint8_t)((wide && remote ? 0x40 : 0) | m->length);
    if (!remote)
        memcpy(b + DATA, m->data, m->length);
    c->r[CANINTF] |= (uint8_t)(RX0 << to);
}

/* Bits of a frame that only the chip itself sees, without stuffed ones. */
static nh_time duration(const nh_msg *m) {
    int bits = (m->flags & NH_EXTENDED ? 67 : 47) + (m->flags & NH_REMOTE ? 0 : 8 * m->length);
    return (nh_time)bits * m->bit_ps;
}

/* The next frame, if there is one and the chip may send. */
static void send(nh_part *p, chip *c) {
    if ((c->mode != NORMAL && c->mode != INSIDE) || !c->runs || c->off || c->sending != NONE || c->stale ||
        c->r[CANCTRL] & ABAT)
        return;
    int best = NONE;
    for (int i = 0; i < BUFFERS; i++)
        if (c->r[TXB + 16 * i] & TXREQ && (best == NONE || (c->r[TXB + 16 * i] & 3) >= (c->r[TXB + 16 * best] & 3)))
            best = i;
    if (best == NONE)
        return;
    const uint8_t *b = c->r + TXB + 16 * best;
    bool wide = b[SIDL] & EXTENDED, remote = b[DLC] & 0x40;
    uint32_t sid = (uint32_t)b[SIDH] << 3 | b[SIDL] >> 5;
    nh_msg m = {.bit_ps = bit_length(c)};
    m.id = wide ? sid << 18 | (b[SIDL] & 3u) << 16 | (uint32_t)b[EID8] << 8 | b[EID0] : sid;
    m.flags = (uint8_t)((wide ? NH_EXTENDED : 0) | (remote ? NH_REMOTE : 0));
    m.length = (b[DLC] & 15) > 8 ? 8 : b[DLC] & 15;
    if (!remote)
        memcpy(m.data, b + DATA, m.length);
    c->sending = (int8_t)best;
    c->flying = m;
    if (c->mode == INSIDE)
        at(p, c, LOOPED, duration(&m));
    else
        nh_send(p, PORT_CAN, &m);
}

static void go_on(nh_part *p, chip *c) {
    settle(p, c);
    send(p, c);
    show(p, c);
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    chip *c = state;
    (void)port;
    if (c->stale) {
        c->stale--;
        send(p, c);
        return;
    }
    uint8_t *control = c->r + TXB + 16 * c->sending;
    if (good) {
        c->r[CANINTF] |= (uint8_t)(TX0 << c->sending);
        *control &= (uint8_t)~TXREQ;
        if (c->tec)
            set_errors(p, c, c->tec - 1, c->rec);
    } else {
        *control |= TXERR;
        c->r[CANINTF] |= MERR;
        if (*control & TXREQ && c->r[CANCTRL] & (ABAT | OSM))
            *control = (uint8_t)((*control & ~TXREQ) | ABTF);
        /* One that is alone and already passive does not count up. */
        if (m->flags & NH_BAD || !passive(c))
            set_errors(p, c, c->tec + 8, c->rec);
    }
    c->sending = NONE;
    go_on(p, c);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    chip *c = state;
    (void)port;
    if (c->mode == SLEEP) {
        c->r[CANINTF] |= WAK;
        wake_up(p, c);
    } else if (m->flags & NH_BAD) {
        c->r[CANINTF] |= MERR;
        if (c->mode == NORMAL)
            set_errors(p, c, c->tec, c->rec < 128 ? c->rec + 1 : c->rec);
    } else {
        if (c->mode == NORMAL && c->rec)
            set_errors(p, c, c->tec, c->rec > 127 ? 127 : c->rec - 1);
        accept(c, m);
    }
    go_on(p, c);
}

/* -------------------------------------------------------------- registers */

static bool is_filter(uint8_t a) {
    return a < CNF3 && (a & 15) < BFPCTRL;
}

static uint8_t read_register(nh_part *p, const chip *c, uint8_t a) {
    uint8_t v = c->r[a];
    if ((a & 15) == CANSTAT)
        return status(c);
    if ((a & 15) == CANCTRL)
        return c->r[CANCTRL];
    if (is_filter(a))
        return c->mode == CONFIG ? v : 0;
    switch (a) {
    case BFPCTRL:
        return v & (uint8_t) ~((v & 3) << 4);
    case TXRTSCTRL:
        for (int i = 0; i < BUFFERS; i++)
            if (!(v >> i & 1) && nh_level(p, request_pins[i]))
                v |= (uint8_t)(8 << i);
        return v;
    case TEC:
        return (uint8_t)c->tec;
    case REC:
        return (uint8_t)c->rec;
    case EFLG:
        return (uint8_t)(v | errors(c));
    case RXB:
        return (uint8_t)(v | (v & BUKT) >> 1);
    default:
        return v;
    }
}

static void want(chip *c, int buffer) {
    uint8_t *control = c->r + TXB + 16 * buffer;
    if (!(*control & TXREQ))
        *control = (uint8_t)((*control & 3) | TXREQ);
}

static void write_control(nh_part *p, chip *c, uint8_t v) {
    uint8_t was = c->r[CANCTRL];
    if (v >> 5 > CONFIG && (v ^ was) >> 5)
        nh_fault(p, "CANCTRL asks for mode %d, which does not exist", v >> 5);
    if (c->mode == SLEEP && v >> 5 != SLEEP)
        nh_fault(p, "the chip sleeps, and a mode asked for now is not taken: wake it with WAKIE and WAKIF first");
    c->r[CANCTRL] = v;
    for (int i = 0; i < BUFFERS && v & ABAT; i++) {
        uint8_t *control = c->r + TXB + 16 * i;
        if (*control & TXREQ && c->sending != i)
            *control = (uint8_t)((*control & ~TXREQ) | ABTF);
    }
    if ((v ^ was) & 7)
        feed(p, c);
}

static void write_register(nh_part *p, chip *c, uint8_t a, uint8_t v) {
    if ((a & 15) == CANCTRL) {
        write_control(p, c, v);
        return;
    }
    if ((a & 15) == CANSTAT || a == TEC || a == REC)
        return;
    if (is_filter(a)) {
        bool second = (a & 3) == 1;
        if (c->mode == CONFIG)
            c->r[a] = second ? v & (a < MASKS ? 0xeb : 0xe3) : v;
        c->filtered = c->filtered || (c->mode == CONFIG && a < MASKS);
        return;
    }
    if (a >= TXB && a < RXB) {
        int i = (a - TXB) / 16;
        uint8_t *control = c->r + TXB + 16 * i;
        if (a & 15) {
            if (*control & TXREQ && !c->told_busy) {
                c->told_busy = true;
                nh_fault(p, "buffer %d is written while its frame still waits to be sent", i);
            }
            c->r[a] = (a & 15) == SIDL ? v & 0xeb : (a & 15) == DLC ? v & 0x4f : v;
            return;
        }
        *control = (uint8_t)((*control & ~3) | (v & 3));
        if (v & TXREQ)
            want(c, i);
        else
            *control &= (uint8_t)~TXREQ;
        return;
    }
    switch (a) {
    case BFPCTRL:
        c->r[a] = v & 0x3f;
        break;
    case TXRTSCTRL:
    case CNF3:
    case CNF2:
    case CNF1:
        if (c->mode != CONFIG)
            break;
        c->r[a] = v & (a == TXRTSCTRL ? 0x07 : a == CNF3 ? 0xc7 : 0xff);
        if (a == CNF3)
            feed(p, c);
        if (a == CNF3 && v & 0x80 && !c->told_left) {
            c->told_left = true;
            nh_note(p, "pulses of SOF at CLKOUT are not computed here");
        }
        break;
    case CANINTE:
        c->r[a] = v;
        listen(p, c);
        break;
    case CANINTF:
        c->r[a] = v;
        if (c->mode == SLEEP && v & c->r[CANINTE] & WAK)
            wake_up(p, c);
        break;
    case EFLG:
        c->r[a] = v & (OVER0 | OVER1);
        break;
    case RXB:
        c->r[a] = (uint8_t)((c->r[a] & 0x09) | (v & (EVERYTHING | BUKT)));
        break;
    case RXB + 16:
        c->r[a] = (uint8_t)((c->r[a] & 0x0f) | (v & EVERYTHING));
        break;
    default:
        break; /* what a frame has brought is only read */
    }
}

/* -------------------------------------------------------------------- SPI */

static uint8_t read_status(const chip *c) {
    uint8_t v = c->r[CANINTF] & 3;
    for (int i = 0; i < BUFFERS; i++)
        v |= (uint8_t)((c->r[TXB + 16 * i] & TXREQ ? 4 : 0) << 2 * i | (c->r[CANINTF] >> (2 + i) & 1) << (3 + 2 * i));
    return v;
}

static uint8_t receive_status(const chip *c) {
    uint8_t flags = c->r[CANINTF] & 3;
    if (!flags)
        return 0;
    const uint8_t *b = c->r + (flags & 1 ? RXB : RXB + 16);
    uint8_t hit = flags & 1 ? b[0] & 1 : b[0] & 7;
    if (!(flags & 1) && hit < 2)
        hit += 6;
    return (uint8_t)(flags << 6 | (b[SIDL] & EXTENDED ? 0x10 : 0) | (b[0] & REMOTE) | hit);
}

static uint8_t fetch(nh_part *p, chip *c) {
    uint8_t v = read_register(p, c, c->address);
    c->address = (c->address + 1) & 127;
    return v;
}

static bool modifiable(uint8_t a) {
    return (a & 15) == CANCTRL || a == BFPCTRL || a == TXRTSCTRL || (a >= CNF3 && a <= EFLG) || (a >= TXB && !(a & 15));
}

/* A byte has come; `out` becomes the one that goes out next, if the chip `talks`. */
static void take(nh_part *p, chip *c, uint8_t v) {
    enum { RESET = 0xc0, READ = 3, WRITE = 2, MODIFY = 5, STATUS = 0xa0, RX_STATUS = 0xb0 };
    int n = c->at;
    c->at = n < 255 ? (uint8_t)(n + 1) : 255;
    if (n == 0) {
        c->command = v;
        if (!c->reset && v != RESET && !c->told_reset) {
            c->told_reset = true;
            nh_fault(p, "after power-on the registers hold anything until RESET is low for 2 us or the command "
                        "0xC0 comes");
        }
        if (v == RESET) {
            defaults(p, c);
        } else if ((v & 0xf9) == 0x90) {
            c->address = (uint8_t)(RXB + 16 * (v >> 2 & 1) + (v >> 1 & 1 ? DATA : SIDH));
            c->taken = (uint8_t)(1 + (v >> 2 & 1));
        } else if ((v & 0xf8) == 0x40 && (v & 7) < 6) {
            c->address = (uint8_t)(TXB + 16 * (v >> 1 & 3) + (v & 1 ? DATA : SIDH));
        } else if ((v & 0xf8) == 0x80) {
            for (int i = 0; i < BUFFERS; i++)
                if (v >> i & 1)
                    want(c, i);
        }
    }
    bool reads_buffer = (c->command & 0xf9) == 0x90, loads = (c->command & 0xf8) == 0x40 && (c->command & 7) < 6;
    if (n == 1 && (c->command == READ || c->command == WRITE || c->command == MODIFY))
        c->address = v & 127;
    if ((loads && n >= 1) || (c->command == WRITE && n >= 2)) {
        write_register(p, c, c->address, v);
        c->address = (c->address + 1) & 127;
    }
    if (c->command == MODIFY && n == 2)
        c->mask = modifiable(c->address) ? v : 0xff;
    if (c->command == MODIFY && n == 3)
        write_register(p, c, c->address, (uint8_t)((read_register(p, c, c->address) & ~c->mask) | (v & c->mask)));
    c->talks = true;
    if (reads_buffer || (c->command == READ && n >= 1))
        c->out = fetch(p, c);
    else if (c->command == STATUS)
        c->out = read_status(c);
    else if (c->command == RX_STATUS)
        c->out = receive_status(c);
    else
        c->talks = false;
    go_on(p, c);
}

static void select_chip(chip *c) {
    c->at = c->bits = c->taken = 0;
    c->last = 0;
    c->talks = false;
}

static void close(nh_part *p, chip *c) {
    if (c->taken) {
        c->r[CANINTF] &= (uint8_t)~c->taken;
        go_on(p, c);
    }
    select_chip(c);
}

/* False while a reset lasts, by the pin or after power-on. */
static bool hears(nh_part *p, chip *c) {
    if (!nh_level(p, PIN_RESET))
        return false;
    if (!c->up && !c->told_early && !c->at) {
        c->told_early = true;
        nh_fault(p, "a transfer comes within 128 periods of the clock after a reset, and is not taken");
    }
    return c->up;
}

static void clock(nh_part *p, chip *c, bool high) {
    if (!high) {
        nh_drive(p, PIN_SO, !c->talks ? NH_Z : c->out >> (7 - c->bits) & 1 ? NH_HIGH : NH_LOW);
        return;
    }
    if (!hears(p, c))
        return;
    c->in = (uint8_t)(c->in << 1 | nh_level(p, PIN_SI));
    if (++c->bits == 8) {
        c->bits = 0;
        take(p, c, c->in);
    }
}

static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    chip *c = state;
    if (!bits) {
        /* Modes 0 and 3: the level at which the clock rests tells them apart. */
        nh_listen(p, port, &(nh_msg){.flags = nh_level(p, PIN_SCK) ? NH_CPOL | NH_CPHA : 0});
        select_chip(c);
        return 0;
    }
    if (!hears(p, c))
        return 0;
    double rate = c->last ? 8 * (double)NH_S / (double)(nh_now(p) - c->last) : 0;
    if (rate > 1.02 * 10e6 && !c->told_speed) {
        c->told_speed = true;
        nh_fault(p, "SCK has %.1f MHz, 10 MHz are allowed", rate / 1e6);
    }
    c->last = nh_now(p);
    take(p, c, (uint8_t)in);
    return c->talks ? c->out : 0;
}

/* -------------------------------------------------------------- callbacks */

static void clock_runs(nh_part *p, chip *c, double hertz) {
    bool ran = c->runs;
    c->hertz = hertz;
    c->fed = true;
    double most = nh_volts(p, PIN_VDD) < 4.45 ? 25e6 : 40e6;
    if (hertz > 0 && (hertz < 0.99e6 || hertz > 1.01 * most))
        nh_fault(p, "OSC1 has %.3f MHz: 1 MHz to %.0f MHz are allowed at this supply", hertz / 1e6, most / 1e6);
    if (c->mode == SLEEP)
        return;
    if (c->up && ran && hertz > 0) {
        listen(p, c);
        feed(p, c);
    } else {
        start_clock(p, c);
        listen(p, c);
    }
}

static bool pwm(nh_part *p, void *state, int pin, const nh_pulses *pulses) {
    if (pin != PIN_OSC1)
        return false;
    clock_runs(p, state, pulses->hertz);
    return true;
}

/* A clock that comes edge by edge counts once two periods in a row are the same. */
static void tick(nh_part *p, chip *c) {
    nh_time now = nh_now(p), before = c->period;
    c->period = c->rose ? now - c->rose : 0;
    c->rose = now;
    double hertz = c->period ? (double)NH_S / (double)c->period : 0;
    if (before && fabs((double)before * hertz / (double)NH_S - 1) < 0.01 && fabs(hertz - c->hertz) > 0.01 * hertz)
        clock_runs(p, c, hertz);
    if (c->due[MISSED] == NH_NEVER)
        at(p, c, MISSED, 10 * NH_US);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_OSC1) {
        if (high)
            tick(p, c);
    } else if (pin == PIN_RESET) {
        if (!high)
            defaults(p, c);
    } else if (pin == PIN_CS) {
        if (high)
            close(p, c);
        else
            select_chip(c);
        nh_drive(p, PIN_SO, NH_Z);
    } else if (pin == PIN_SCK && !nh_level(p, PIN_CS)) {
        clock(p, c, high);
    }
    for (int i = 0; i < BUFFERS; i++)
        if (pin == request_pins[i] && !high && c->up && c->r[TXRTSCTRL] >> i & 1) {
            want(c, i);
            go_on(p, c);
        }
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    for (int i = 0; i < EVENT_COUNT; i++) {
        if (c->due[i] > now)
            continue;
        c->due[i] = NH_NEVER;
        if (i == CLOCKED) {
            c->runs = c->up = true;
            if (c->mode == SLEEP) {
                /* It wakes up listening, and stays there until it is told otherwise. */
                c->r[CANCTRL] = (uint8_t)((c->r[CANCTRL] & 31) | LISTEN << 5);
                c->mode = LISTEN;
                forget_errors(c);
            }
            listen(p, c);
            feed(p, c);
        } else if (i == LOOPED) {
            nh_msg m = c->flying;
            accept(c, &m);
            sent(p, c, PORT_CAN, &m, true);
        } else if (i == MISSED) {
            /* Four periods without an edge: nobody says that such a clock has stopped. */
            if (now - c->rose > 4 * c->period)
                clock_runs(p, c, 0);
            else
                at(p, c, MISSED, 10 * NH_US);
        } else {
            forget_errors(c);
            c->r[CANINTF] |= ERR;
            listen(p, c);
        }
    }
    go_on(p, c);
    ask(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    memset(c, 0, sizeof *c);
    if (!on)
        return;
    for (int i = 0; i < EVENT_COUNT; i++)
        c->due[i] = NH_NEVER;
    c->sending = NONE;
    c->hertz = nh_param(p, PARAM_CRYSTAL);
    nh_drive(p, PIN_TXCAN, NH_HIGH);
    nh_drive(p, PIN_OSC2, NH_LOW);
    nh_drive(p, PIN_SO, NH_Z);
    for (int i = 0; i < BUFFERS; i++)
        nh_pull(p, request_pins[i], NH_HIGH);
    defaults(p, c);
    /* Low already, so that no edge will come. */
    c->reset = !nh_level(p, PIN_RESET);
    start_clock(p, c);
}

const nh_model mcp2515 = {
    .name = "mcp2515",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .pwm = pwm,
    .spi = spi,
    .heard = heard,
    .sent = sent,
};
