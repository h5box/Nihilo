/* Microchip MCP2518FD, after DS20006027B and the reference manual of its family, DS20005678E.
 *
 * It speaks bit by bit with firmware that moves the wires, and in bytes through a port. The runtime carries
 * whole frames, so that what happens inside of one is not seen: which kind of error destroyed it, the bit
 * ESI, the secondary sample point. The model says so where firmware asks for what it leaves out. */
#include "nh_model.h"
#include <math.h>
#include <string.h>

enum { RESET = 0, WRITE = 2, READ = 3, WRITE_CRC = 10, READ_CRC = 11, WRITE_SAFE = 12 };
enum { CON = 0x00, NBT = 0x04, DBT = 0x08, TDC = 0x0c, TBC = 0x10, TSCON = 0x14, VEC = 0x18, INT = 0x1c };
enum { RXIF = 0x20, TXIF = 0x24, RXOVIF = 0x28, TXATIF = 0x2c, TXREQ = 0x30, TREC = 0x34, DIAG0 = 0x38, DIAG1 = 0x3c };
enum { TEFCON = 0x40, TEFSTA = 0x44, TEFUA = 0x48, TXQ = 0x50, FLTCON = 0x1d0, FLTOBJ = 0x1f0, FLT_END = 0x2f0 };
enum { RAM = 0x400, RAM_END = 0xc00, OSC = 0xe00, IOCON = 0xe04, CRC = 0xe08, ECCCON = 0xe0c, ECCSTAT = 0xe10 };

enum { NORMAL, SLEEP, INSIDE, LISTEN, CONFIG, OUTSIDE, CLASSIC, RESTRICTED }; /* modes */
/* CiCON */
#define ABAT 0x08000000u
#define TXQEN 0x00100000u
#define STEF 0x00080000u
#define RTXAT 0x00010000u
#define BRSDIS 0x1000u
#define CON_FIXED 0x001f0160u
#define CON_FREE 0xff001e1fu
/* CiINT */
enum { IVM = 0x8000, WAK = 0x4000, CERR = 0x2000, SERR = 0x1000, RXOV = 0x800, TXAT = 0x400, SPICRC = 0x200 };
enum { TEF = 0x10, MOD = 8, TBCO = 4, RXI = 2, TXI = 1 };
/* The FIFOs: 0 is the transmit queue, 32 the one of transmit events. */
enum { EVENTS = 32, FIFOS = 33, NONE = -1 };
#define FIFO_FIXED 0xff0000a0u
#define FIFO_FREE 0x007f005fu
enum { FRESET = 4, SEND = 2, UINC = 1 }; /* of the second byte */
enum { TXEN = 0x80, RTREN = 0x40, RXTSEN = 0x20, ABORTED = 0x80, ERRED = 0x20, TRIED = 0x10, OVER = 8 };
/* OSC and IOCON */
enum { SCLKDIV = 0x10, LPMEN = 8, OSCDIS = 4, PLLEN = 1, XSTBYEN = 0x40 };
#define INTOD 0x40000000u
#define SOF 0x20000000u
#define TXCANOD 0x10000000u
/* CiBDIAG1 */
#define DLCMM 0x80000000u
#define TXBOERR 0x00800000u
#define NSTUFERR 0x00100000u
#define NACKERR 0x00040000u
#define NBIT1ERR 0x00020000u

enum { CLOCKED, LOCKED, CHANGED, LOOPED, REJOINED, PAUSED, TURNED, MISSED, EVENT_COUNT };

typedef struct fifo {
    uint32_t con;
    uint32_t used; /* slots of the transmit queue */
    uint16_t start, size;
    uint8_t depth, count, head, tail;
    uint8_t flags; /* of the status register, those that stay */
    bool wanted, aborting;
} fifo;

typedef struct chip {
    nh_time due[EVENT_COUNT];
    nh_time counted;      /* TBC had the value tbc then */
    nh_time rose, period; /* of the clock at OSC1, when it comes edge by edge */
    nh_time last;         /* byte on SPI */
    double hertz;         /* at OSC1 */
    uint32_t con, nbt, dbt, tdc, tbc, tscon, enable, trec, diag0, diag1;
    uint32_t osc, iocon, crc, ecccon;
    uint32_t fltcon[8], filter[64]; /* object and mask in turns */
    uint32_t ram[512];
    fifo f[FIFOS];
    nh_msg flying; /* inside of the chip, in a loopback */
    uint16_t flags;
    uint8_t mode, want;
    uint8_t filhit;
    int8_t sending; /* a FIFO */
    uint8_t slot, tries;
    uint8_t stale;   /* frames on the wire from before a reset */
    bool fed;        /* a clock comes in at OSC1 */
    bool ready, off; /* the clock runs; bus off */
    bool locked;     /* the PLL, if it is on */
    bool noted;      /* that it went off */
    bool told_clock, told_speed, told_left, told_stamp, told_early;
    /* a transfer */
    uint8_t command, in, out, bits;
    uint8_t word[4];
    uint16_t address, begun, at, length, sum, theirs;
} chip;

static void send(nh_part *p, chip *c);

/* ------------------------------------------------------------------- time */

/* A PLL that has not locked is no clock yet: nobody says what comes out of it. */
static double source(const chip *c) {
    return !c->ready ? 0 : !(c->osc & PLLEN) ? c->hertz : c->locked ? 10 * c->hertz : 0;
}
static double system_clock(const chip *c) {
    return source(c) / (c->osc & SCLKDIV ? 2 : 1);
}
static uint32_t picoseconds(double hertz, uint32_t quanta) {
    return hertz > 0 ? (uint32_t)(quanta / hertz * 1e12 + 0.5) : 0;
}
static uint32_t slow_bit(const chip *c) {
    return picoseconds(system_clock(c), ((c->nbt >> 24) + 1) * (3 + (c->nbt >> 16 & 255) + (c->nbt >> 8 & 127)));
}
static uint32_t fast_bit(const chip *c) {
    return picoseconds(system_clock(c), ((c->dbt >> 24) + 1) * (3 + (c->dbt >> 16 & 31) + (c->dbt >> 8 & 15)));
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

/* Seconds that TBC needs for a step, or 0. */
static double step(const chip *c) {
    double hertz = system_clock(c);
    return c->tscon & 0x10000 && hertz > 0 ? ((c->tscon & 1023) + 1) / hertz : 0;
}
static uint32_t stamp(nh_part *p, const chip *c) {
    double s = step(c);
    return s > 0 ? c->tbc + (uint32_t)((double)(nh_now(p) - c->counted) / (double)NH_S / s + 1e-6) : c->tbc;
}
/* Before anything that changes how TBC runs, and after it. */
static void stop_counting(nh_part *p, chip *c) {
    c->tbc = stamp(p, c);
    c->counted = nh_now(p);
}
static void count_on(nh_part *p, chip *c) {
    double s = step(c);
    if (!(c->tscon & 0x10000))
        c->tbc = 0;
    c->counted = nh_now(p);
    c->due[TURNED] = NH_NEVER;
    if (s > 0)
        c->due[TURNED] = nh_now(p) + (nh_time)((4294967296.0 - c->tbc) * s * (double)NH_S + 0.5);
    ask(p, c);
}

/* ------------------------------------------------------------------ flags */

static bool transmits(const chip *c, int i) {
    return i == 0 || (i < EVENTS && c->f[i].con & TXEN);
}

static uint8_t state_of(const chip *c, int i) {
    const fifo *f = &c->f[i];
    uint8_t v = f->flags;
    int depth = f->depth ? f->depth : 1;
    if (transmits(c, i))
        return v | (f->count ? 0 : 4) | (i && 2 * f->count <= depth ? 2 : 0) | (f->count < depth ? 1 : 0);
    return v | (f->count >= depth ? 4 : 0) | (f->count && 2 * f->count >= depth ? 2 : 0) | (f->count ? 1 : 0);
}

/* One bit for each FIFO of a kind that has one of its enabled flags set. */
static uint32_t pending(const chip *c, bool out, uint8_t flags) {
    uint32_t v = 0;
    for (int i = 0; i < EVENTS; i++)
        if (transmits(c, i) == out && c->f[i].con & state_of(c, i) & flags)
            v |= 1u << i;
    return v;
}

static uint16_t interrupts(const chip *c) {
    uint32_t v = c->flags;
    v |= pending(c, false, 7) ? RXI : 0;
    v |= pending(c, true, 7) ? TXI : 0;
    v |= pending(c, false, OVER) ? RXOV : 0;
    v |= pending(c, true, TRIED) ? TXAT : 0;
    v |= c->f[EVENTS].con & state_of(c, EVENTS) & 15 ? TEF : 0;
    v |= c->crc >> 24 & c->crc >> 16 & 3 ? SPICRC : 0;
    return (uint16_t)v;
}

static uint32_t highest(uint32_t bits) {
    uint32_t n = 0x40;
    for (uint32_t i = 0; i < 32; i++)
        n = bits >> i & 1 ? i : n;
    return n;
}

static uint32_t vector(const chip *c) {
    static const struct {
        uint16_t flag;
        uint8_t code;
    } codes[] = {{TXAT, 0x4a}, {TEF, 0x49},  {IVM, 0x48}, {MOD, 0x47}, {TBCO, 0x46},
                 {SERR, 0x45}, {RXOV, 0x43}, {WAK, 0x42}, {CERR, 0x41}};
    uint32_t rx = pending(c, false, 7), tx = pending(c, true, 7), code = highest(rx | tx);
    uint32_t on = interrupts(c) & c->enable >> 16;
    for (int i = (int)(sizeof codes / sizeof *codes) - 1; i >= 0; i--)
        if (on & codes[i].flag)
            code = codes[i].code;
    return highest(rx) << 24 | highest(tx) << 16 | (uint32_t)c->filhit << 8 | code;
}

static void show(nh_part *p, const chip *c) {
    uint32_t on = interrupts(c) & c->enable >> 16;
    nh_out rest = c->iocon & INTOD ? NH_Z : NH_HIGH;
    nh_drive(p, PIN_INT, on ? NH_LOW : rest);
    if (!(c->iocon >> 25 & 1))
        nh_drive(p, PIN_INT1, on & RXI ? NH_LOW : rest);
    else
        nh_drive(p, PIN_INT1, c->iocon & 2 ? NH_Z : c->iocon >> 9 & 1 ? NH_HIGH : NH_LOW);
    if (c->iocon & XSTBYEN)
        nh_drive(p, PIN_INT0, c->mode == SLEEP ? NH_HIGH : NH_LOW);
    else if (!(c->iocon >> 24 & 1))
        nh_drive(p, PIN_INT0, on & TXI ? NH_LOW : rest);
    else
        nh_drive(p, PIN_INT0, c->iocon & 1 ? NH_Z : c->iocon >> 8 & 1 ? NH_HIGH : NH_LOW);
}

static void leave_out(nh_part *p, chip *c) {
    if (!c->told_left)
        nh_note(p, "pulses of SOF at CLKO, identifiers of 12 bits and TXCAN as open drain are not computed here");
    c->told_left = true;
}

/* The clock, what goes with it, and the typical supply currents, which are given for 40 MHz. */
static void feed(nh_part *p, chip *c) {
    static const uint8_t divide[4] = {1, 2, 4, 10};
    double hertz = source(c);
    nh_load(p, PIN_VDD, c->mode == SLEEP ? (c->osc & LPMEN ? 4e-6 : 15e-6) : hertz > 0 ? 15e-3 : 15e-6);
    if (hertz > 0 && !(c->iocon & SOF))
        nh_pwm(p, PIN_CLKO, hertz / divide[c->osc >> 5 & 3], 0.5);
    else
        nh_drive(p, PIN_CLKO, NH_LOW);
}

/* ------------------------------------------------------------------ FIFOs */

static void empty(fifo *f) {
    f->count = f->head = f->tail = 0;
    f->flags = 0;
    f->used = 0;
    f->wanted = f->aborting = false;
}

static int payload(const fifo *f) {
    static const uint8_t sizes[8] = {8, 12, 16, 20, 24, 32, 48, 64};
    return sizes[f->con >> 29];
}

/* The place of every FIFO in the memory, in the order of section 3.3. */
static void lay_out(nh_part *p, chip *c) {
    static const int order[2] = {EVENTS, 0};
    int next = 0;
    for (int k = 0; k < FIFOS; k++) {
        int i = k < 2 ? order[k] : k - 1;
        fifo *f = &c->f[i];
        bool there = i == EVENTS ? (c->con & STEF) != 0 : i || c->con & TXQEN;
        f->depth = there ? (uint8_t)((f->con >> 24 & 31) + 1) : 0;
        f->start = (uint16_t)next;
        f->size = (uint16_t)(i == EVENTS ? 8 + (f->con & RXTSEN ? 4 : 0)
                                         : 8 + payload(f) + (!transmits(c, i) && f->con & RXTSEN ? 4 : 0));
        next += f->depth * f->size;
        bool in_use = i && i < EVENTS ? (f->con & 0xff0000ffu) != 0 : there;
        if (in_use && next > 2048)
            nh_fault(p, "FIFO %d ends at byte %d of the message memory, which has 2048", i, next);
    }
}

static uint32_t *object(chip *c, int i, int slot) {
    int word = (c->f[i].start + slot * c->f[i].size) / 4;
    return c->ram + (word <= 512 - 19 ? word : 0);
}

static int length_of(uint32_t dlc, bool fd) {
    static const uint8_t longer[7] = {12, 16, 20, 24, 32, 48, 64};
    return dlc <= 8 ? (int)dlc : fd ? longer[dlc - 9] : 8;
}
static uint32_t code_of(int length) {
    uint32_t dlc = 0;
    while (length_of(dlc, true) < length)
        dlc++;
    return dlc;
}

/* Lower wins on the bus: eleven bits, then the frame with no more than these. */
static uint32_t rank(const uint32_t *t) {
    return (t[0] & 0x7ff) << 19 | (t[1] & 0x10 ? 1u << 18 | (t[0] >> 11 & 0x3ffff) : 0);
}

/* Room behind the head: the next free slot of the queue, the next one of a FIFO. */
static void advance(chip *c, int i) {
    fifo *f = &c->f[i];
    if (i)
        f->head = (uint8_t)((f->head + 1) % f->depth);
    else
        for (int k = 0; k < f->depth; k++) {
            f->head = (uint8_t)((f->head + 1) % f->depth);
            if (!(f->used >> f->head & 1))
                break;
        }
}

static int next_slot(chip *c, int i) {
    fifo *f = &c->f[i];
    int best = f->tail;
    if (!i)
        for (int k = 0, found = 0; k < f->depth; k++)
            if (f->used >> k & 1 && (!found || rank(object(c, 0, k)) < rank(object(c, 0, best)))) {
                best = k;
                found = 1;
            }
    return best;
}

/* ------------------------------------------------------------------- mode */

static bool on_the_bus(const chip *c) {
    return !c->off && (c->mode == NORMAL || c->mode == CLASSIC || c->mode == OUTSIDE);
}

static bool passive(const chip *c) {
    return (c->trec >> 8 & 255) > 127 || (c->trec & 255) > 127;
}

static void listen(nh_part *p, chip *c) {
    nh_msg as = {.bit_ps = slow_bit(c), .fast_ps = fast_bit(c)};
    bool hears = as.bit_ps && !c->off && (c->mode == NORMAL || c->mode == CLASSIC || c->mode == LISTEN);
    hears = hears || (as.bit_ps && c->mode == RESTRICTED) || (as.bit_ps && c->mode == SLEEP && c->enable >> 16 & WAK);
    as.flags = c->mode == CLASSIC ? 0 : NH_FD;
    if (c->mode == LISTEN || c->mode == SLEEP)
        as.flags |= NH_SILENT;
    else if (c->mode == RESTRICTED || passive(c))
        as.flags |= NH_PASSIVE;
    nh_listen(p, PORT_CAN, hears ? &as : NULL);
}

static void enter(nh_part *p, chip *c, uint8_t mode) {
    uint8_t before = c->mode;
    c->due[CHANGED] = NH_NEVER;
    if (before == CONFIG && mode != SLEEP) {
        double hertz = system_clock(c);
        if (!c->told_clock && (hertz < 1e6 || hertz > 40.4e6)) {
            c->told_clock = true;
            nh_fault(p, "the system clock is %.3f MHz; 20 MHz or 40 MHz is what the chip is made for", hertz / 1e6);
        }
        if (c->tdc >> 24 & 1 || c->iocon & (SOF | TXCANOD))
            leave_out(p, c);
        c->trec = c->diag0 = c->diag1 = 0;
        lay_out(p, c);
    }
    stop_counting(p, c);
    c->mode = mode;
    if (mode == SLEEP)
        listen(p, c); /* as long as the clock tells the rate */
    if (mode == CONFIG || mode == SLEEP) {
        for (int i = 0; i < FIFOS; i++)
            empty(&c->f[i]);
        c->trec = 0x200000;
        c->off = false;
        c->due[REJOINED] = c->due[PAUSED] = NH_NEVER;
    }
    if (mode == SLEEP) {
        c->osc |= OSCDIS;
        c->ready = c->locked = false;
        c->due[CLOCKED] = c->due[LOCKED] = NH_NEVER;
    }
    if ((before == SLEEP ? CONFIG : before) != (mode == SLEEP ? CONFIG : mode))
        c->flags |= MOD;
    count_on(p, c);
    if (mode != SLEEP)
        listen(p, c);
    feed(p, c);
    show(p, c);
}

/* The mode that is asked for, as soon as the chip may change. */
static void settle(nh_part *p, chip *c) {
    if (c->want == c->mode || c->sending != NONE || c->mode == SLEEP) {
        c->due[CHANGED] = NH_NEVER;
        ask(p, c);
        return;
    }
    if (c->mode != CONFIG || c->want == SLEEP)
        enter(p, c, c->want);
    else if (slow_bit(c) && c->due[CHANGED] == NH_NEVER)
        at(p, c, CHANGED, 11 * (nh_time)slow_bit(c)); /* that many recessive bits */
}

static void request(nh_part *p, chip *c) {
    static const char *const names[8] = {"normal",        "sleep", "loopback", "listen only",
                                         "configuration", "loop",  "CAN 2.0",  "restricted"};
    uint8_t want = c->con >> 24 & 7, now = c->mode;
    bool normal = now == NORMAL || now == CLASSIC, to_normal = want == NORMAL || want == CLASSIC;
    bool quiet = now == LISTEN || now == RESTRICTED, to_quiet = want == LISTEN || want == RESTRICTED;
    if (want != now && now != CONFIG && want != CONFIG && want != SLEEP && !(normal && to_quiet) &&
        !(quiet && to_normal)) {
        nh_fault(p, "from the mode \"%s\" to \"%s\" the way goes through configuration", names[now], names[want]);
        return;
    }
    c->want = want;
    settle(p, c);
}

/* The document gives no time of its own to the PLL, only the 3 ms from the supply "to final frequency"
 * (table 7-3, TOSCSTAB): that this is also its longest time to lock is an estimate. A crystal that has just
 * started has used these 3 ms for both. */
static void lock(nh_part *p, chip *c, bool at_once) {
    if (!c->ready || !(c->osc & PLLEN)) {
        c->locked = false;
        c->due[LOCKED] = NH_NEVER;
    } else if (at_once) {
        c->locked = true;
    } else if (!c->locked && c->due[LOCKED] == NH_NEVER) {
        at(p, c, LOCKED, 3 * NH_MS);
    }
}

static void start_clock(nh_part *p, chip *c, bool crystal) {
    c->ready = c->locked = false;
    c->due[CLOCKED] = c->due[LOCKED] = NH_NEVER;
    /* The longest time of a crystal; no typical one is given. */
    if (c->hertz > 0)
        at(p, c, CLOCKED, crystal ? 3 * NH_MS : 1);
    feed(p, c);
}

static void defaults(chip *c) {
    c->con = 0x04180760;
    c->nbt = 0x003e0f0f;
    c->dbt = 0x000e0303;
    c->tdc = 0x00021000;
    c->tbc = c->tscon = c->enable = c->diag0 = c->diag1 = 0;
    c->trec = 0x200000;
    c->osc = 0x60;
    c->iocon = 0x03000003;
    c->crc = c->ecccon = 0;
    c->flags = 0;
    c->filhit = 0;
    memset(c->fltcon, 0, sizeof c->fltcon);
    memset(c->filter, 0, sizeof c->filter);
    memset(c->f, 0, sizeof c->f);
    for (int i = 0; i < EVENTS; i++)
        c->f[i].con = 0x00600000;
    c->f[0].con |= TXEN;
    if (c->sending != NONE && c->mode != INSIDE)
        c->stale++;
    c->mode = c->want = CONFIG;
    c->sending = NONE;
    c->off = false;
    for (int i = 0; i < EVENT_COUNT; i++)
        c->due[i] = i == CLOCKED || i == MISSED ? c->due[i] : NH_NEVER;
}

static void reset(nh_part *p, chip *c) {
    defaults(c);
    c->locked = false;
    listen(p, c);
    ask(p, c);
    feed(p, c);
    show(p, c);
}

static void wake_up(nh_part *p, chip *c, bool by_the_bus) {
    bool lost = c->osc & LPMEN;
    c->mode = c->want = CONFIG;
    if (lost)
        reset(p, c);
    c->osc &= ~(uint32_t)OSCDIS;
    c->con = (c->con & ~0x07000000u) | (uint32_t)CONFIG << 24;
    if (by_the_bus)
        c->flags |= WAK;
    listen(p, c);
    start_clock(p, c, !c->fed);
    show(p, c);
}

/* ------------------------------------------------------------------ errors */

static void set_errors(nh_part *p, chip *c, int tec, int rec) {
    uint32_t before = c->trec >> 16;
    uint32_t v = (tec > 127 ? 0x10u : 0) | (rec > 127 ? 8u : 0) | (tec > 95 && tec < 128 ? 4u : 0) |
                 (rec > 95 && rec < 128 ? 2u : 0);
    v |= v & 6 ? 1 : 0;
    c->trec = v << 16 | (uint32_t)(tec & 255) << 8 | (uint32_t)rec;
    /* Up to a warning, to passive and back from it; not back from a warning. */
    if ((v & ~before & 0x1e) || (before & ~v & 0x18 && tec < 256))
        c->flags |= CERR;
    if (tec > 255) {
        c->off = true;
        if (!c->noted)
            nh_note(p, "it has left the bus after more than 255 errors while sending: is its transceiver on, and "
                       "do all nodes use one bit rate?");
        c->noted = true;
        c->trec = 0x20u << 16;
        c->flags |= CERR;
        for (int i = 0; i < EVENTS; i++)
            if (transmits(c, i))
                empty(&c->f[i]);
        at(p, c, REJOINED, 128 * 11 * (nh_time)slow_bit(c));
    }
    listen(p, c);
}

static void count_up(uint32_t *diag, int shift) {
    if ((*diag >> shift & 255) < 255)
        *diag += 1u << shift;
}

/* ---------------------------------------------------------------- frames */

static void put_words(uint32_t *to, const uint8_t *from, int n) {
    for (int i = 0; i < n; i += 4) {
        uint32_t w = 0;
        for (int k = 0; k < 4 && i + k < n; k++)
            w |= (uint32_t)from[i + k] << (8 * k);
        to[i / 4] = w;
    }
}

static bool matches(const chip *c, int i, const nh_msg *m, uint32_t sid, uint32_t eid) {
    uint32_t object = c->filter[2 * i], mask = c->filter[2 * i + 1], differ;
    bool wide = m->flags & NH_EXTENDED;
    if (mask >> 30 & 1 && (object >> 30 & 1) != wide)
        return false;
    differ = (object ^ (sid | eid << 11)) & mask;
    if (differ & 0x7ff)
        return false;
    if (wide)
        return !(differ & 0x1ffff800);
    int bits = c->con & 31;
    bits = bits > 18 ? 18 : bits;
    bits = bits > 8 * m->length ? 8 * m->length : bits;
    for (int k = 0; k < bits; k++) {
        bool data = m->data[k / 8] >> (7 - k % 8) & 1;
        if (mask >> (11 + k) & 1 && (object >> (11 + k) & 1) != data)
            return false;
    }
    return true;
}

static void store(nh_part *p, chip *c, int i, int filter, const nh_msg *m, uint32_t sid, uint32_t eid) {
    fifo *f = &c->f[i];
    uint32_t *r = object(c, i, f->head);
    bool fd = m->flags & NH_FD;
    int room = payload(f), n = m->flags & NH_REMOTE ? 0 : m->length;
    r[0] = sid | eid << 11;
    r[1] = (uint32_t)filter << 11 | (fd ? 0x80u : 0) | (fd && m->fast_ps ? 0x40u : 0) |
           (m->flags & NH_REMOTE ? 0x20u : 0) | (m->flags & NH_EXTENDED ? 0x10u : 0) | code_of(m->length);
    int next = 2;
    if (f->con & RXTSEN)
        r[next++] = stamp(p, c);
    if (n > room) {
        n = room;
        c->flags |= IVM;
        c->diag1 |= DLCMM;
    }
    put_words(r + next, m->data, n);
    f->head = (uint8_t)((f->head + 1) % f->depth);
    f->count++;
    c->filhit = (uint8_t)filter;
}

/* A frame has come without an error: the first filter that fits and has room takes it. */
static void accept(nh_part *p, chip *c, const nh_msg *m) {
    bool wide = m->flags & NH_EXTENDED;
    uint32_t sid = wide ? m->id >> 18 : m->id, eid = wide ? m->id & 0x3ffff : 0;
    int over = NONE;
    c->diag1 = (c->diag1 & 0xffff0000u) | ((c->diag1 + 1) & 0xffff);
    for (int i = 0; i < 32; i++) {
        uint32_t con = c->fltcon[i / 4] >> (8 * (i % 4));
        int to = con & 31;
        fifo *f = &c->f[to];
        if (!(con & 0x80) || !to || !matches(c, i, m, sid, eid))
            continue;
        if (transmits(c, to)) {
            if (!(m->flags & NH_REMOTE) || !(f->con & RTREN))
                return;
            if (f->count) {
                f->wanted = true;
                c->filhit = (uint8_t)i;
                return;
            }
            over = over == NONE ? to : over;
        } else if (f->count < f->depth) {
            store(p, c, to, i, m, sid, eid);
            return;
        } else {
            over = over == NONE ? to : over;
        }
    }
    if (over != NONE)
        c->f[over].flags |= OVER;
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    chip *c = state;
    int tec = c->trec >> 8 & 255, rec = c->trec & 255;
    (void)port;
    if (c->mode == SLEEP) {
        wake_up(p, c, true);
        return;
    }
    bool counts = c->mode == NORMAL || c->mode == CLASSIC;
    if (m->flags & NH_BAD) {
        /* Others end it with six equal bits, or it does not hold together here. */
        c->diag1 |= NSTUFERR;
        c->flags |= IVM;
        count_up(&c->diag0, 0);
        if (counts)
            set_errors(p, c, tec, rec < 128 ? rec + 1 : rec);
    } else {
        if (counts && rec)
            set_errors(p, c, tec, rec > 127 ? 127 : rec - 1);
        accept(p, c, m);
    }
    send(p, c);
    show(p, c);
}

/* Bits of a frame that only the chip itself sees, without stuffed ones. */
static nh_time duration(const nh_msg *m) {
    nh_time slow = m->bit_ps, fast = m->fast_ps ? m->fast_ps : slow, n = m->flags & NH_REMOTE ? 0 : m->length;
    nh_time id = m->flags & NH_EXTENDED ? 33 : 13;
    if (!(m->flags & NH_FD))
        return (id + 34 + 8 * n) * slow;
    return (id + (id == 13 ? 4 : 3) + 13) * slow + (5 + 8 * n + (n > 16 ? 32 : 27)) * fast;
}

/* The next frame, if there is one and the chip may send. */
static void send(nh_part *p, chip *c) {
    if ((!on_the_bus(c) && c->mode != INSIDE) || c->sending != NONE || c->want != c->mode || c->con & ABAT ||
        c->stale || c->due[PAUSED] != NH_NEVER)
        return;
    int best = NONE;
    for (int i = 0; i < EVENTS; i++) {
        const fifo *f = &c->f[i];
        uint32_t priority = f->con >> 16 & 31;
        if (transmits(c, i) && f->wanted &&
            (best == NONE || priority > (c->f[best].con >> 16 & 31) ||
             (priority == (c->f[best].con >> 16 & 31) && best != 0)))
            best = i;
    }
    if (best == NONE)
        return;
    fifo *f = &c->f[best];
    c->slot = (uint8_t)next_slot(c, best);
    const uint32_t *t = object(c, best, c->slot);
    bool wide = t[1] & 0x10, fd = t[1] & 0x80 && c->mode != CLASSIC;
    int n = length_of(t[1] & 15, fd);
    if (n > payload(f)) {
        c->flags |= IVM;
        c->diag1 |= DLCMM;
        f->wanted = false;
        nh_fault(p, "a frame of %d bytes lies in FIFO %d, whose objects hold %d", n, best, payload(f));
        return;
    }
    nh_msg m = {.bit_ps = slow_bit(c), .length = (uint8_t)n};
    m.id = wide ? (t[0] & 0x7ff) << 18 | (t[0] >> 11 & 0x3ffff) : t[0] & 0x7ff;
    m.flags = (uint8_t)((wide ? NH_EXTENDED : 0) | (fd ? NH_FD : 0) | (!fd && t[1] & 0x20 ? NH_REMOTE : 0));
    m.fast_ps = fd && t[1] & 0x40 && !(c->con & BRSDIS) ? fast_bit(c) : 0;
    for (int i = 0; i < n && !(m.flags & NH_REMOTE); i++)
        m.data[i] = (uint8_t)(t[2 + i / 4] >> (8 * (i % 4)));
    c->sending = (int8_t)best;
    c->flying = m;
    if (c->mode == INSIDE)
        at(p, c, LOOPED, duration(&m));
    else
        nh_send(p, PORT_CAN, &m);
}

/* The frame that was sent is gone from its FIFO, and a note of it goes to the events. */
static void remove_sent(nh_part *p, chip *c) {
    fifo *f = &c->f[c->sending], *e = &c->f[EVENTS];
    const uint32_t *t = object(c, c->sending, c->slot);
    if (c->con & STEF) {
        if (e->count < e->depth) {
            uint32_t *to = object(c, EVENTS, e->head);
            to[0] = t[0];
            to[1] = t[1];
            if (e->con & RXTSEN)
                to[2] = stamp(p, c);
            e->head = (uint8_t)((e->head + 1) % e->depth);
            e->count++;
        } else {
            e->flags |= OVER;
        }
    }
    f->count--;
    f->used &= ~(1u << c->slot);
    f->tail = (uint8_t)((c->slot + 1) % f->depth);
    if (!f->count)
        f->wanted = false;
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    chip *c = state;
    int tec = c->trec >> 8 & 255, rec = c->trec & 255;
    (void)port;
    if (c->stale) {
        c->stale--;
        return;
    }
    fifo *f = &c->f[c->sending];
    /* A loopback needs nobody to acknowledge. */
    good = good || (c->mode == OUTSIDE && !(m->flags & NH_BAD));
    if (f->count && good) {
        remove_sent(p, c);
        c->tries = 0;
        c->diag1 = (c->diag1 & 0xffff0000u) | ((c->diag1 + 1) & 0xffff);
        if (tec)
            set_errors(p, c, tec - 1, rec);
        int share = c->con >> 28;
        if (share)
            at(p, c, PAUSED, (nh_time)(share > 11 ? 4096 : 1 << share) * slow_bit(c));
        if (c->mode == OUTSIDE)
            accept(p, c, &c->flying);
    } else if (!good) {
        f->flags |= ERRED;
        c->flags |= IVM;
        c->diag1 |= m->flags & NH_BAD ? NBIT1ERR : NACKERR;
        count_up(&c->diag0, 8);
        c->tries++;
        int allowed = f->con >> 21 & 3;
        if (c->con & RTXAT && allowed < 2 && c->tries >= (allowed ? 4 : 1)) {
            f->wanted = false;
            f->flags |= TRIED;
            c->tries = 0;
        }
        /* One that is alone and already passive does not count up. */
        if (m->flags & NH_BAD || !passive(c))
            set_errors(p, c, tec + 8, rec);
    }
    if (f->aborting) {
        f->flags |= f->wanted ? ABORTED : 0;
        f->wanted = f->aborting = false;
    }
    c->sending = NONE;
    settle(p, c);
    send(p, c);
    show(p, c);
}

/* -------------------------------------------------------------- registers */

static uint32_t read_register(nh_part *p, const chip *c, uint16_t a) {
    uint32_t v = 0;
    if (a >= TXQ && a < FLTCON) {
        int i = (a - TXQ) / 12;
        const fifo *f = &c->f[i];
        switch ((a - TXQ) % 12) {
        case 0:
            return f->con | (c->mode == CONFIG ? 0x400u : 0) | (f->wanted ? 0x200u : 0);
        case 4:
            return (uint32_t)(!transmits(c, i) ? f->head : i ? f->tail : c->slot) << 8 | state_of(c, i);
        default:
            return f->start + (uint32_t)(transmits(c, i) ? f->head : f->tail) * f->size;
        }
    }
    if (a >= FLTCON && a < FLTOBJ)
        return c->fltcon[(a - FLTCON) / 4];
    if (a >= FLTOBJ && a < FLT_END)
        return c->filter[(a - FLTOBJ) / 4];
    switch (a) {
    case CON:
        return c->con | (uint32_t)(c->mode == SLEEP ? CONFIG : c->mode) << 21 | (c->sending != NONE ? 0x800u : 0);
    case NBT:
        return c->nbt;
    case DBT:
        return c->dbt;
    case TDC:
        return c->tdc;
    case TBC:
        return stamp(p, c);
    case TSCON:
        return c->tscon;
    case VEC:
        return vector(c);
    case INT:
        return c->enable | interrupts(c);
    case RXIF:
        return pending(c, false, 7);
    case TXIF:
        return pending(c, true, 7);
    case RXOVIF:
        return pending(c, false, OVER);
    case TXATIF:
        return pending(c, true, TRIED);
    case TXREQ:
        for (int i = 0; i < EVENTS; i++)
            v |= (uint32_t)c->f[i].wanted << i;
        return v;
    case TREC:
        return c->trec;
    case DIAG0:
        return c->diag0;
    case DIAG1:
        return c->diag1;
    case TEFCON:
        return c->f[EVENTS].con | (c->mode == CONFIG ? 0x400u : 0);
    case TEFSTA:
        return state_of(c, EVENTS);
    case TEFUA:
        return c->f[EVENTS].start + (uint32_t)c->f[EVENTS].tail * c->f[EVENTS].size;
    case OSC:
        return c->osc | (c->ready ? 0x400u : 0) | (c->locked ? 0x100u : 0) | (c->osc & SCLKDIV ? 0x1000u : 0);
    case IOCON:
        return c->iocon | (nh_level(p, PIN_INT1) ? 0x20000u : 0) | (nh_level(p, PIN_INT0) ? 0x10000u : 0);
    case CRC:
        return c->crc;
    case ECCCON:
        return c->ecccon;
    default:
        return 0; /* as DEVID at E14 */
    }
}

static void stop_sending(chip *c, int i) {
    fifo *f = &c->f[i];
    if (!f->wanted)
        return;
    if (c->sending == i) {
        f->aborting = true;
    } else {
        f->wanted = false;
        f->flags |= ABORTED;
    }
}

static void want(chip *c, int i) {
    fifo *f = &c->f[i];
    if (!transmits(c, i) || !f->count || c->mode == CONFIG || c->mode == LISTEN || c->mode == RESTRICTED)
        return;
    f->wanted = true;
    f->flags &= (uint8_t) ~(ABORTED | ERRED);
}

/* The second byte of the control register of a FIFO. */
static void command(nh_part *p, chip *c, int i, uint8_t v) {
    fifo *f = &c->f[i];
    if (c->mode == CONFIG || c->mode == SLEEP || !f->depth)
        return;
    if (v & FRESET && c->sending != i)
        empty(f);
    if (v & UINC && transmits(c, i)) {
        if (f->count == f->depth) {
            nh_fault(p, "FIFO %d is full, and one more frame is written to it", i);
        } else {
            f->count++;
            f->used |= 1u << f->head;
            advance(c, i);
        }
    } else if (v & UINC && f->count) {
        f->count--;
        f->tail = (uint8_t)((f->tail + 1) % f->depth);
    } else if (v & UINC) {
        nh_fault(p, "FIFO %d is empty, and one more frame is taken from it", i);
    }
    if (i == EVENTS)
        return;
    if (v & SEND)
        want(c, i);
    else
        stop_sending(c, i);
}

static void change(uint32_t *reg, uint32_t mask, uint32_t v) {
    *reg = (*reg & ~mask) | (v & mask);
}

/* One byte, `sel` tells which of the word. */
static void write_byte(nh_part *p, chip *c, uint16_t address, uint8_t byte) {
    uint16_t a = address & 0xffc;
    int k = address & 3;
    uint32_t sel = 0xffu << (8 * k), v = (uint32_t)byte << (8 * k), fixed = c->mode == CONFIG ? sel : 0;
    if (a == TEFCON || (a >= TXQ && a < FLTCON)) {
        int i = a == TEFCON ? EVENTS : (a - TXQ) / 12, part = a == TEFCON ? 0 : (a - TXQ) % 12;
        fifo *f = &c->f[i];
        if (part == 0) {
            change(&f->con, sel & (i == EVENTS ? 0x0fu : i ? FIFO_FREE : 0x007f0015u), v);
            change(&f->con, fixed & (i == EVENTS ? 0x1f000020u : i ? FIFO_FIXED : 0xff000000u), v);
            if (k == 1)
                command(p, c, i, byte);
        } else if (part == 4 && k == 0) {
            f->flags &= byte;
        }
    } else if (a >= FLTCON && a < FLTOBJ) {
        uint32_t *r = &c->fltcon[(a - FLTCON) / 4];
        change(r, sel & (*r & sel & 0x80808080u ? 0x80808080u : 0x9f9f9f9fu), v);
    } else if (a >= FLTOBJ && a < FLT_END) {
        int i = (a - FLTOBJ) / 8;
        if (!(c->fltcon[i / 4] >> (8 * (i % 4)) & 0x80))
            change(&c->filter[(a - FLTOBJ) / 4], sel & 0x7fffffffu, v);
    }
    switch (a) {
    case CON:
        change(&c->con, sel & CON_FREE, v);
        change(&c->con, fixed & CON_FIXED, v);
        if (k == 3) {
            if (c->con & ABAT) {
                for (int i = 0; i < EVENTS; i++)
                    stop_sending(c, i);
                c->con &= ~ABAT;
            }
            request(p, c);
        }
        break;
    case NBT:
        change(&c->nbt, fixed & 0xffff7f7fu, v);
        break;
    case DBT:
        change(&c->dbt, fixed & 0xff1f0f0fu, v);
        break;
    case TDC:
        change(&c->tdc, fixed & 0x03037f3fu, v);
        break;
    case TBC:
        stop_counting(p, c);
        change(&c->tbc, sel, v);
        count_on(p, c);
        break;
    case TSCON:
        stop_counting(p, c);
        change(&c->tscon, sel & 0x000703ffu, v);
        count_on(p, c);
        if (c->tscon >> 16 & 1 && !(c->tscon >> 17 & 1) && !c->told_stamp) {
            c->told_stamp = true;
            nh_note(p, "times are taken at the end of a frame, as with TSEOF = 1, whatever TSEOF says");
        }
        break;
    case INT:
        change(&c->enable, sel & 0xff1f0000u, v);
        c->flags &= (uint16_t)(~sel | v);
        break;
    case TXREQ:
        for (int i = 8 * k; i < 8 * k + 8; i++)
            if (v >> i & 1)
                want(c, i);
        break;
    case DIAG0:
        change(&c->diag0, sel, v);
        break;
    case DIAG1:
        change(&c->diag1, sel, v);
        break;
    case TEFSTA:
        if (k == 0)
            c->f[EVENTS].flags &= byte;
        break;
    case OSC:
        if (k)
            break;
        change(&c->osc, 0x60 | LPMEN, v);
        if (c->mode == SLEEP) {
            if (!(v & OSCDIS))
                wake_up(p, c, false);
            break;
        }
        stop_counting(p, c);
        change(&c->osc, fixed & (SCLKDIV | PLLEN), v);
        lock(p, c, false);
        count_on(p, c);
        feed(p, c);
        break;
    case IOCON:
        change(&c->iocon, sel & 0x73000343u, v);
        if (c->iocon & (SOF | TXCANOD))
            leave_out(p, c);
        feed(p, c);
        break;
    case CRC:
        change(&c->crc, sel & 0x03000000u, v);
        c->crc &= ~(sel & 0x00030000u) | v;
        break;
    case ECCCON:
        change(&c->ecccon, sel & 0x7f07, v);
        break;
    default:
        break;
    }
}

/* -------------------------------------------------------------------- SPI */

static uint16_t add(uint16_t sum, uint8_t byte) {
    sum ^= (uint16_t)(byte << 8);
    for (int i = 0; i < 8; i++)
        sum = (uint16_t)(sum << 1 ^ (sum & 0x8000 ? 0x8005 : 0));
    return sum;
}

static bool in_ram(uint16_t a) {
    return a >= RAM && a < RAM_END;
}
static uint16_t follower(uint16_t a) {
    return a == RAM_END - 1 ? RAM : (a + 1) & 0xfff;
}
static uint8_t head_length(const chip *c) {
    return c->command == READ_CRC || c->command == WRITE_CRC ? 3 : 2;
}

/* The memory runs on the system clock, and SCK may have 0.85 of half of it (table 7-6, note 3). */
static bool too_early(nh_part *p, chip *c) {
    if (!c->ready || !(c->osc & PLLEN) || c->locked)
        return false;
    if (!c->told_early)
        nh_fault(p, "the memory is used before the PLL has locked: wait until PLLRDY is set in OSC, not only OSCRDY");
    c->told_early = true;
    return true;
}

static uint8_t fetch(nh_part *p, chip *c) {
    uint16_t a = c->address;
    c->address = follower(a);
    if (in_ram(a) && too_early(p, c))
        return 0;
    uint32_t w = in_ram(a) ? c->ram[(a - RAM) / 4] : read_register(p, c, a & 0xffc);
    return (uint8_t)(w >> (8 * (a & 3)));
}

static void put(nh_part *p, chip *c, uint8_t v) {
    uint16_t a = c->address;
    c->address = follower(a);
    if (!in_ram(a)) {
        if ((a & 0xffc) == IOCON && a != c->begun)
            nh_fault(p, "IOCON has to be written byte by byte, each with a WRITE of its own");
        write_byte(p, c, a, v);
        return;
    }
    c->word[a & 3] = v;
    if ((a & 3) == 3 && !too_early(p, c))
        c->ram[(a - RAM) / 4] =
            c->word[0] | (uint32_t)c->word[1] << 8 | (uint32_t)c->word[2] << 16 | (uint32_t)c->word[3] << 24;
}

static void mismatch(chip *c) {
    if (c->theirs != c->sum)
        c->crc = (c->crc & 0xffff0000u) | 0x10000u | c->sum;
}

/* A byte has come; `out` becomes the one that goes out next. */
static void take(nh_part *p, chip *c, uint8_t v) {
    int n = c->at, head;
    c->at = n < 0xffff ? (uint16_t)(n + 1) : 0xffff;
    if (n == 0) {
        c->command = v >> 4;
        c->address = (uint16_t)((v & 15) << 8);
        c->sum = 0xffff;
    }
    head = head_length(c);
    if (n == 1) {
        c->address |= v;
        if (in_ram(c->address))
            c->address &= 0xffc;
        c->begun = c->address;
        c->length = in_ram(c->address) ? 4 : 1; /* of WRITE_SAFE */
    }
    if (n == 2 && head == 3)
        c->length = (uint16_t)(in_ram(c->address) ? 4 * v : v);
    c->out = 0;
    if (n < head)
        c->sum = add(c->sum, v);
    int from = n - head, next = from + 1; /* places in the data of this byte, and of the next */
    switch (c->command) {
    case WRITE:
        if (from >= 0)
            put(p, c, v);
        break;
    case READ:
        if (next >= 0)
            c->out = fetch(p, c);
        break;
    case READ_CRC:
        if (next >= 0 && next < c->length) {
            c->out = fetch(p, c);
            c->sum = add(c->sum, c->out);
        } else if (next == c->length) {
            c->out = (uint8_t)(c->sum >> 8);
        } else if (next == c->length + 1) {
            c->out = (uint8_t)c->sum;
        }
        break;
    case WRITE_CRC:
    case WRITE_SAFE:
        if (from < 0)
            break;
        if (from < c->length) {
            c->sum = add(c->sum, v);
            if (c->command == WRITE_CRC)
                put(p, c, v);
            else
                c->word[from] = v;
        } else if (from == c->length) {
            c->theirs = (uint16_t)(v << 8);
        } else if (from == c->length + 1) {
            c->theirs |= v;
            mismatch(c);
            if (c->command == WRITE_SAFE && c->theirs == c->sum) {
                uint8_t data[4];
                memcpy(data, c->word, 4);
                for (int i = 0; i < c->length; i++)
                    put(p, c, data[i]);
            }
        }
        break;
    default:
        break;
    }
    send(p, c);
    show(p, c);
}

static void close(nh_part *p, chip *c) {
    int whole = head_length(c) + c->length + 2;
    if (c->at >= 2 && c->command == RESET && !c->begun) {
        reset(p, c);
        count_on(p, c);
    } else if (c->at && (c->command == READ_CRC || c->command == WRITE_CRC || c->command == WRITE_SAFE) &&
               c->at < whole) {
        c->crc |= 0x20000;
        show(p, c);
    }
    c->at = c->bits = 0;
    c->out = 0;
}

static void select_chip(nh_part *p, chip *c) {
    c->at = c->bits = 0;
    c->out = 0;
    c->last = 0;
    if (c->mode == SLEEP && c->osc & LPMEN)
        wake_up(p, c, false);
}

static void clock(nh_part *p, chip *c, bool high) {
    if (!high) {
        nh_drive(p, PIN_SDO, c->out >> (7 - c->bits) & 1 ? NH_HIGH : NH_LOW);
        return;
    }
    c->in = (uint8_t)(c->in << 1 | nh_level(p, PIN_SDI));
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
        select_chip(p, c);
        return 0;
    }
    double hertz = system_clock(c), most = 0.425 * hertz;
    if (c->last && hertz > 0 && !c->told_speed) {
        double rate = 8 * (double)NH_S / (double)(nh_now(p) - c->last);
        if (rate > 1.02 * most) {
            c->told_speed = true;
            nh_fault(p, "SCK has %.1f MHz; with a system clock of %.0f MHz %.1f MHz are allowed", rate / 1e6,
                     hertz / 1e6, most / 1e6);
        }
    }
    c->last = nh_now(p);
    take(p, c, (uint8_t)in);
    return c->out;
}

/* -------------------------------------------------------------- callbacks */

static void clock_runs(nh_part *p, chip *c, double hertz) {
    stop_counting(p, c);
    c->hertz = hertz;
    c->fed = true;
    if (hertz > 0 && (hertz < 2e6 || hertz > 40.4e6))
        nh_fault(p, "OSC1 has %.3f MHz: 2 MHz to 40 MHz are allowed", hertz / 1e6);
    if (c->mode != SLEEP)
        start_clock(p, c, false);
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
    } else if (pin == PIN_CS) {
        if (high)
            close(p, c);
        else
            select_chip(p, c);
        nh_drive(p, PIN_SDO, high ? NH_Z : NH_LOW);
    } else if (pin == PIN_SCK && !nh_level(p, PIN_CS)) {
        clock(p, c, high);
    }
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    for (int i = 0; i < EVENT_COUNT; i++) {
        if (c->due[i] > now)
            continue;
        c->due[i] = NH_NEVER;
        switch (i) {
        case CLOCKED:
            stop_counting(p, c);
            c->ready = true;
            lock(p, c, !c->fed);
            count_on(p, c);
            feed(p, c);
            settle(p, c);
            listen(p, c);
            break;
        case LOCKED:
            stop_counting(p, c);
            c->locked = true;
            count_on(p, c);
            feed(p, c);
            settle(p, c);
            listen(p, c);
            break;
        case MISSED: /* Four periods without an edge: nobody says that such a clock has stopped. */
            if (now - c->rose > 4 * c->period)
                clock_runs(p, c, 0);
            else
                at(p, c, MISSED, 10 * NH_US);
            break;
        case CHANGED:
            enter(p, c, c->want);
            break;
        case LOOPED: {
            nh_msg m = c->flying;
            accept(p, c, &m);
            sent(p, c, PORT_CAN, &m, true);
            break;
        }
        case REJOINED:
            c->off = false;
            c->trec = 0;
            c->diag1 |= TXBOERR;
            c->flags |= CERR;
            listen(p, c);
            break;
        case TURNED:
            c->tbc = 0;
            c->flags |= TBCO;
            count_on(p, c);
            break;
        default:
            break;
        }
    }
    send(p, c);
    show(p, c);
    ask(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    memset(c, 0, sizeof *c);
    if (!on)
        return;
    c->due[CLOCKED] = c->due[MISSED] = NH_NEVER;
    c->sending = NONE;
    c->hertz = nh_param(p, PARAM_CRYSTAL);
    nh_drive(p, PIN_TXCAN, NH_HIGH);
    nh_drive(p, PIN_OSC2, NH_LOW);
    nh_drive(p, PIN_SDO, NH_Z);
    reset(p, c);
    start_clock(p, c, true);
}

const nh_model mcp2518fd = {
    .name = "mcp2518fd",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .pwm = pwm,
    .spi = spi,
    .heard = heard,
    .sent = sent,
};
