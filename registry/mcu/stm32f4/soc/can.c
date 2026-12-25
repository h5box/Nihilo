/* can.c - CAN1 and CAN2 (RM chapter 32, bxCAN): three mailboxes to send from, two FIFOs of three frames,
 * 28 filter banks that both share, error counters, bus-off, sleep, silent and loop back mode.
 *
 * Frames are messages: the runtime settles who goes first and what a frame meets. So the model does
 * not know when a frame of its own has begun. It counts as begun once it is handed over: a request that
 * is aborted later still goes out, and a more urgent frame waits for it. For the same reason ALST never
 * comes, RXM never says that a receiver is active, a node that sleeps is woken by the end of a frame
 * instead of its beginning, and what an error was is a guess, see can_error().
 *
 * Left out and refused: time triggered communication, and with it time stamps. */

enum {
    CAN_MCR = 0x00,
    CAN_MSR = 0x04,
    CAN_TSR = 0x08,
    CAN_RF0R = 0x0c,
    CAN_RF1R = 0x10,
    CAN_IER = 0x14,
    CAN_ESR = 0x18,
    CAN_BTR = 0x1c,
    CAN_TX = 0x180,
    CAN_RX = 0x1b0,
    CAN_BOXES_END = 0x1d0,
    CAN_FMR = 0x200,
    CAN_FM1R = 0x204,
    CAN_FS1R = 0x20c,
    CAN_FFA1R = 0x214,
    CAN_FA1R = 0x21c,
    CAN_BANK = 0x240,
    CAN_BANKS_END = 0x320,
};
/* MCR */
#define CAN_INRQ BIT(0)
#define CAN_SLEEP BIT(1)
#define CAN_TXFP BIT(2)
#define CAN_RFLM BIT(3)
#define CAN_NART BIT(4)
#define CAN_AWUM BIT(5)
#define CAN_ABOM BIT(6)
#define CAN_TTCM BIT(7)
#define CAN_RESET BIT(15)
/* MSR */
#define CAN_INAK BIT(0)
#define CAN_SLAK BIT(1)
#define CAN_ERRI BIT(2)
#define CAN_WKUI BIT(3)
#define CAN_SLAKI BIT(4)
/* TSR, for the first mailbox; those of the others are 8 bits apart */
#define CAN_RQCP 1u
#define CAN_TXOK 2u
#define CAN_TERR 8u
#define CAN_RESULTS 0xfu
#define CAN_ABRQ 0x80u
/* RFxR */
#define CAN_FULL BIT(3)
#define CAN_FOVR BIT(4)
#define CAN_RFOM BIT(5)
/* IER, whose lowest bits are those of the mailboxes and FIFOs */
#define CAN_WKUIE BIT(16)
#define CAN_SLKIE BIT(17)
#define CAN_ERRIE BIT(15)
#define CAN_LECIE BIT(11)
/* ESR */
#define CAN_EWGF BIT(0)
#define CAN_EPVF BIT(1)
#define CAN_BOFF BIT(2)
/* BTR */
#define CAN_LBKM BIT(30)
#define CAN_SILM BIT(31)
/* The first word of a mailbox */
#define CAN_TXRQ BIT(0)
#define CAN_RTR BIT(1)
#define CAN_IDE BIT(2)
/* FMR */
#define CAN_FINIT BIT(0)

enum { LEC_NONE = 0, LEC_STUFF = 1, LEC_ACK = 3, LEC_BIT1 = 4, LEC_BIT0 = 5 };
/* Bits: 11 recessive ones end the wait for the bus, 128 times as many the state bus-off (RM 32.7.6). */
enum { CAN_IDLE_BITS = 11, CAN_RECOVERY = 128 };

static const uint8_t can_blocks[CANS] = {B_CAN1, B_CAN2};
#define CAN_NAME blocks[can_blocks[n]].name

static uint32_t can_quanta(const bxcan *f) {
    return 1 + (f->btr >> 16 & 15) + 1 + (f->btr >> 20 & 7) + 1;
}
static uint64_t can_clock_fs(const chip *c, int n) {
    return c->rcc.hclk * bus_cycles(c, can_blocks[n]);
}
static uint32_t can_bit(const chip *c, int n) {
    const bxcan *f = &c->can[n];
    return (uint32_t)((can_clock_fs(c, n) * ((f->btr & 0x3ff) + 1) * can_quanta(f) + 500) / 1000);
}

static bool can_passive(const bxcan *f) {
    return f->tec > 127 || f->rec > 127;
}
static uint32_t can_state(const bxcan *f) {
    return (f->tec > 95 || f->rec > 95 ? CAN_EWGF : 0) | (can_passive(f) ? CAN_EPVF : 0) | (f->off ? CAN_BOFF : 0);
}

/* RM figure 348 */
static void can_tell(nh_part *p, chip *c, int n) {
    static const uint8_t irqs[CANS][4] = {{IRQ_CAN1_TX, IRQ_CAN1_RX0, IRQ_CAN1_RX1, IRQ_CAN1_SCE},
                                          {IRQ_CAN2_TX, IRQ_CAN2_RX0, IRQ_CAN2_RX1, IRQ_CAN2_SCE}};
    bxcan *f = &c->can[n];
    uint32_t calls = (f->ier & 1) && (f->tsr & (CAN_RQCP * 0x10101)) ? 1 : 0;
    for (int k = 0; k < 2; k++) {
        uint32_t wanted = f->ier >> (1 + 3 * k) & 7;
        const can_fifo *q = &f->rx[k];
        if ((q->fill ? wanted & 1 : 0) | (q->flags >> 2 & wanted & 6))
            calls |= 2u << k;
    }
    if (((f->ier & CAN_ERRIE) && (f->msr & CAN_ERRI)) || ((f->ier & CAN_WKUIE) && (f->msr & CAN_WKUI)) ||
        ((f->ier & CAN_SLKIE) && (f->msr & CAN_SLAKI)))
        calls |= 8;
    uint32_t changed = calls ^ f->calls;
    f->calls = (uint8_t)calls;
    for (int i = 0; i < 4; i++)
        if (changed >> i & 1)
            irq_line(p, c, irqs[n][i], calls >> i & 1);
}

/* ------------------------------------------------------------ the counters */

static void can_counted(bxcan *f, uint32_t before) {
    if (can_state(f) & ~before & f->ier >> 8 & 7)
        f->msr |= CAN_ERRI;
}

/* The rules of ISO 11898-1, 12.1.4. A message does not say what went wrong with it, so of the errors
 * that a node can see the likeliest is shown, and a receiver never counts the 8 for having been the
 * first to notice. */
static void can_error(bxcan *f, uint8_t code, bool sending) {
    uint32_t before = can_state(f);
    f->lec = code;
    if (f->ier & CAN_LECIE)
        f->msr |= CAN_ERRI;
    if (!sending)
        f->rec = (uint8_t)(f->rec < 128 ? f->rec + 1 : 128);
    else if (code != LEC_ACK || !can_passive(f))
        f->tec = (uint16_t)(f->tec + 8);
    f->off = f->tec > 255;
    can_counted(f, before);
}
static void can_well(bxcan *f, bool sent) {
    if (sent)
        f->tec -= f->tec > 0;
    else
        f->rec = (uint8_t)(f->rec > 127 ? 120 : f->rec - (f->rec > 0));
    f->lec = LEC_NONE;
}

/* --------------------------------------------------------------- receiving */

/* RM figure 342: which of the filters of a bank lets this frame in, or -1 */
static int can_bank_match(const can_filters *f, int bank, uint32_t id) {
    const uint32_t *r = f->bank[bank];
    bool list = f->fm >> bank & 1;
    if (f->fs >> bank & 1) {
        uint32_t first = (id ^ r[0]) & ~1u, second = (id ^ r[1]) & ~1u;
        if (list)
            return !first ? 0 : !second ? 1 : -1;
        return first & r[1] ? -1 : 0;
    }
    uint32_t half = id >> 21 << 5 | (id & CAN_RTR ? BIT(4) : 0) | (id & CAN_IDE ? BIT(3) : 0) | (id >> 18 & 7);
    for (int i = 0; i < (list ? 4 : 2); i++) {
        uint32_t a = list ? r[i / 2] >> 16 * (i & 1) & 0xffff : r[i] & 0xffff, mask = list ? 0xffff : r[i] >> 16;
        if (!((half ^ a) & mask))
            return i;
    }
    return -1;
}

/* RM 32.7.4: filters are counted for each FIFO, those of banks that are off too. That CAN2 begins to count
 * at its first bank the manual does not say; it is assumed. */
static void can_accept(chip *c, int n, const nh_msg *m) {
    bxcan *f = &c->can[n];
    const can_filters *all = &c->filters;
    if ((all->fmr & CAN_FINIT) || !block_on(c, B_CAN1))
        return;
    uint32_t id = (m->flags & NH_EXTENDED ? m->id << 3 | CAN_IDE : m->id << 21) | (m->flags & NH_REMOTE ? CAN_RTR : 0);
    int split = (int)(all->fmr >> 8 & 63), last = n || split > CAN_BANKS ? CAN_BANKS : split;
    int best = -1, into = 0, numbers[2] = {0, 0}, index = 0;
    for (int i = n ? split : 0; i < last; i++) {
        int k = all->ffa >> i & 1, wide = all->fs >> i & 1, list = all->fm >> i & 1;
        int match = all->fa >> i & 1 ? can_bank_match(all, i, id) : -1, rank = 2 * wide + list;
        if (match >= 0 && rank > best) {
            best = rank;
            into = k;
            index = numbers[k] + match;
        }
        numbers[k] += 1 << (!wide + list);
    }
    if (best < 0)
        return;
    can_fifo *q = &f->rx[into];
    uint32_t to = q->fill;
    if (q->fill == CAN_DEEP) {
        q->flags |= CAN_FOVR;
        if (f->mcr & CAN_RFLM)
            return;
        to = CAN_DEEP - 1;
    } else if (++q->fill == CAN_DEEP) {
        q->flags |= CAN_FULL;
    }
    uint32_t *e = q->frame[(q->get + to) % CAN_DEEP];
    e[0] = id;
    e[1] = (uint32_t)index << 8 | (m->flags & NH_REMOTE ? 0 : m->length); /* RM 32.9.3, DLC */
    for (uint32_t i = 0; i < m->length && !(m->flags & NH_REMOTE); i++)
        e[2 + i / 4] = merged(e[2 + i / 4], m->data[i], i & 3, 1);
}

static void can_wire(nh_part *p, chip *c, int n);
static void can_mode(nh_part *p, chip *c, int n);

static void can_heard(nh_part *p, chip *c, int n, const nh_msg *m) {
    bxcan *f = &c->can[n];
    if ((f->msr & CAN_SLAK) && (f->mcr & CAN_SLEEP)) { /* RM 32.4.3 */
        f->msr |= CAN_WKUI;
        if (f->mcr & CAN_AWUM)
            f->mcr &= ~CAN_SLEEP;
        can_mode(p, c, n);
        can_tell(p, c, n);
        return;
    }
    if (!f->joined || (f->btr & CAN_LBKM))
        return;
    if (m->flags & (NH_BAD | NH_FD)) {
        can_error(f, LEC_STUFF, false); /* the error flag of somebody else, or its own reading of CAN FD */
    } else {
        can_well(f, false);
        can_accept(c, n, m);
    }
    can_wire(p, c, n);
    can_tell(p, c, n);
}

/* ----------------------------------------------------------------- sending */

/* RM 32.7.1: the order is that in which the frames would win on the bus. */
static uint32_t can_rank(const bxcan *f, int box) {
    uint32_t id = f->tx[box][0], remote = !!(id & CAN_RTR);
    return id & CAN_IDE ? (id & 0xffe00000u) | BIT(20) | (id >> 3 & 0x3ffff) << 1 | remote
                        : (id & 0xffe00000u) | remote;
}
static bool can_before(const bxcan *f, int a, int b) {
    if (f->mcr & CAN_TXFP)
        return f->asked[a] < f->asked[b];
    uint32_t first = can_rank(f, a), second = can_rank(f, b);
    return first < second || (first == second && a < b);
}
/* Of the mailboxes that wait the one that goes first, or that goes last; -1 if there is none */
static int can_pick(const bxcan *f, bool last) {
    int best = -1;
    for (int i = 0; i < CAN_DEEP; i++)
        if ((f->pending >> i & 1) && (best < 0 || can_before(f, last ? best : i, last ? i : best)))
            best = i;
    return best;
}

/* The bits of a frame up to the third of the pause behind it, with those that are stuffed in */
static uint32_t can_length(const nh_msg *m) {
    uint8_t bits[128];
    uint32_t count = 0, crc = 0, run = 0, stuffed = 0, last = 2;
#define PUT(value, width)                                                                                              \
    for (int i = (width) - 1; i >= 0; i--)                                                                             \
    bits[count++] = (value) >> i & 1
    bool remote = m->flags & NH_REMOTE;
    PUT(0u, 1);
    if (m->flags & NH_EXTENDED) {
        PUT(m->id >> 18, 11);
        PUT(3u, 2);
        PUT(m->id, 18);
        PUT((uint32_t)remote << 2, 3);
    } else {
        PUT(m->id, 11);
        PUT((uint32_t)remote << 2, 3);
    }
    PUT((uint32_t)m->length, 4);
    for (uint32_t k = 0; k < m->length && !remote; k++)
        PUT(m->data[k], 8);
#undef PUT
    for (uint32_t i = 0; i < count; i++)
        crc = (crc << 1 ^ ((crc >> 14 ^ bits[i]) & 1 ? 0x4599u : 0)) & 0x7fff;
    for (uint32_t i = 0; i < count + 15; i++) {
        uint32_t bit = i < count ? bits[i] : crc >> (14 - (i - count)) & 1;
        run = bit == last ? run + 1 : 1;
        last = bit;
        if (run == 5) {
            stuffed++;
            last = !bit;
            run = 1;
        }
    }
    return count + 15 + stuffed + 13; /* CRC delimiter, two of the acknowledge, seven of the end, three */
}

static bool can_alone(const chip *c, int n) {
    const bxcan *f = &c->can[n];
    return (f->btr & CAN_LBKM) && ((f->btr & CAN_SILM) || !talk_attached(c, TALK_CAN + n));
}

/* Asked where a frame begins: after a reset the rate is too high as well, and programs leave sleep mode with it on
 * their way to the initialization mode. */
static void can_rate(nh_part *p, const chip *c, int n) {
    const bxcan *f = &c->can[n];
    if (can_quanta(f) * (uint64_t)((f->btr & 0x3ff) + 1) * can_clock_fs(c, n) < 990000000)
        nh_fault(p, "%s runs at %.2f Mbit/s, but 1 Mbit/s is the most (RM 32.2)", CAN_NAME, 1e6 / can_bit(c, n));
}

/* The next frame goes to the runtime, which waits until the bus is free. */
static void can_send(nh_part *p, chip *c, int n) {
    bxcan *f = &c->can[n];
    int next = can_pick(f, false);
    if (f->on_wire || !f->joined || next < 0 || (f->btr & (CAN_SILM | CAN_LBKM)) == CAN_SILM)
        return;
    can_rate(p, c, n);
    const uint32_t *e = f->tx[next];
    nh_msg m = {.bit_ps = can_bit(c, n), .length = (uint8_t)(e[1] & 15)};
    m.id = e[0] & CAN_IDE ? e[0] >> 3 : e[0] >> 21;
    m.length = m.length > 8 ? 8 : m.length;
    m.flags = (uint8_t)((e[0] & CAN_IDE ? NH_EXTENDED : 0) | (e[0] & CAN_RTR ? NH_REMOTE : 0));
    for (uint32_t i = 0; i < m.length && !(e[0] & CAN_RTR); i++)
        m.data[i] = (uint8_t)(e[2 + i / 4] >> 8 * (i & 3));
    f->on_wire = (uint8_t)(next + 1);
    f->alone = can_alone(c, n);
    if (f->alone) {
        f->looped = m;
        wait_time(c, WAIT_CAN1 + n, c->now + can_length(&m) * (nh_time)m.bit_ps);
    } else if (talk_attached(c, TALK_CAN + n)) {
        nh_send(p, NH_CHIP_PORT + TALK_CAN + n, &m);
    } else {
        /* Without the pins it hears nothing of its first bit, and gives up after six of the error flag and
         * eight of the delimiter. */
        wait_time(c, WAIT_CAN1 + n, c->now + 26 * (nh_time)m.bit_ps);
    }
}

/* A request is over: the mailbox is empty. */
static void can_release(bxcan *f, int box, uint32_t result) {
    f->pending &= (uint8_t)~BIT(box);
    f->aborts &= (uint8_t)~BIT(box);
    f->tx[box][0] &= ~CAN_TXRQ;
    f->tsr = (f->tsr & ~(CAN_RESULTS << 8 * box)) | (CAN_RQCP | result) << 8 * box;
}

/* `m` is NULL if the frame has met nothing at all. */
static void can_sent(nh_part *p, chip *c, int n, const nh_msg *m, bool good) {
    bxcan *f = &c->can[n];
    if (!f->on_wire)
        return;
    int box = f->on_wire - 1;
    bool broken = !m || (m->flags & NH_BAD), loops = f->btr & CAN_LBKM;
    f->on_wire = 0;
    if (good || (loops && !broken)) {
        can_well(f, true);
        can_release(f, box, CAN_TXOK);
        if (loops)
            can_accept(c, n, m);
    } else {
        /* What it sends does not come back: it reads recessive in its first bit. Else others have
         * raised an error flag. */
        bool returns = m && pad_connected(c, can_blocks[n], SIG_RX) && pad_connected(c, can_blocks[n], SIG_TX);
        can_error(f, !broken ? LEC_ACK : returns ? LEC_BIT1 : LEC_BIT0, true);
        f->tsr = (f->tsr & ~(CAN_RESULTS << 8 * box)) | CAN_TERR << 8 * box;
        if ((f->mcr & CAN_NART) || (f->aborts >> box & 1))
            can_release(f, box, CAN_TERR);
    }
    can_mode(p, c, n);
    can_wire(p, c, n);
    can_send(p, c, n);
    can_tell(p, c, n);
}

/* ------------------------------------------------------------------ the bus */

/* What it sends breaks off, and it hears nothing any more. */
static void can_leave(nh_part *p, chip *c, int n) {
    bxcan *f = &c->can[n];
    if (f->on_wire)
        talk_cut(p, c, TALK_CAN + n);
    f->on_wire = 0;
    f->joined = false;
    f->recovers = 0;
    wait_time(c, WAIT_CAN1 + n, NH_NEVER);
}

/* What the runtime has to know: pins, rate, whether it takes part */
static void can_wire(nh_part *p, chip *c, int n) {
    bxcan *f = &c->can[n];
    int tx = pin_with(c, can_blocks[n], SIG_TX), rx = pin_with(c, can_blocks[n], SIG_RX);
    bool pins = tx != NH_NOWHERE && rx != NH_NOWHERE;
    if (talk_attach(p, c, TALK_CAN + n, pins ? NH_CAN : NH_NO_PORT, tx, rx, NH_NOWHERE)) {
        f->told = 0;
        if (f->on_wire && !f->alone)
            wait_time(c, WAIT_CAN1 + n, c->now + 26 * (nh_time)can_bit(c, n));
    }
    if (!pins)
        return;
    bool asleep = (f->msr & CAN_SLAK) && block_on(c, can_blocks[n]);
    bool hears = (f->joined && !(f->btr & CAN_LBKM)) || asleep, silent = asleep || (f->btr & CAN_SILM);
    uint8_t now = (uint8_t)(1 | hears << 1 | silent << 2 | can_passive(f) << 3);
    if (now == f->told)
        return;
    f->told = now;
    nh_msg as = {.bit_ps = can_bit(c, n)};
    as.flags = (uint8_t)((silent ? NH_SILENT : 0) | (can_passive(f) ? NH_PASSIVE : 0));
    nh_listen(p, NH_CHIP_PORT + TALK_CAN + n, hears && as.bit_ps ? &as : NULL);
}

/* It waits for `bits` recessive bits on the bus. */
static void can_waits(chip *c, int n, uint32_t bits) {
    wait_time(c, WAIT_CAN1 + n, c->now + bits * (nh_time)can_bit(c, n));
}

/* RM figure 336: goes where MCR wants it once the frame of its own is over. */
static void can_mode(nh_part *p, chip *c, int n) {
    bxcan *f = &c->can[n];
    if (f->off && f->joined) { /* it has just gone off */
        can_leave(p, c, n);
        if (!f->noted)
            nh_note(p, "the CAN controller has left the bus after more than 255 errors while sending: is its "
                       "transceiver on, and "
                       "do all nodes use one bit rate?");
        f->noted = true;
        if ((f->mcr & CAN_ABOM) && !(f->mcr & (CAN_INRQ | CAN_SLEEP))) {
            f->recovers = CAN_RECOVERY;
            can_waits(c, n, CAN_RECOVERY * CAN_IDLE_BITS);
        }
    }
    if (f->on_wire || !block_on(c, can_blocks[n]))
        return;
    uint32_t was = f->msr & (CAN_INAK | CAN_SLAK), want = f->mcr & CAN_INRQ ? CAN_INAK : 0;
    if (!want && (f->mcr & CAN_SLEEP))
        want = CAN_SLAK;
    if (want == was) {
        if (want && f->recovers) /* it was about to leave */
            can_leave(p, c, n);
        return;
    }
    if (!want && f->recovers)
        return;
    if (want) {
        can_leave(p, c, n);
        f->msr = (f->msr & ~(was | (was & CAN_SLAK ? CAN_SLAKI : 0))) | want;
        if (want == CAN_SLAK && (f->ier & CAN_SLKIE))
            f->msr |= CAN_SLAKI;
    } else {
        f->recovers = f->off ? CAN_RECOVERY : 1;
        can_waits(c, n, CAN_IDLE_BITS);
    }
    can_wire(p, c, n);
}

static void can_due(nh_part *p, chip *c, int n) {
    bxcan *f = &c->can[n];
    if (f->on_wire) {
        if (f->alone) {
            nh_msg m = f->looped;
            can_sent(p, c, n, &m, true);
        } else {
            can_sent(p, c, n, NULL, false);
        }
        return;
    }
    if (!pad_seen(c, can_blocks[n], SIG_RX) && !(f->btr & CAN_LBKM)) {
        can_waits(c, n, CAN_IDLE_BITS); /* a bus that is held dominant lets nobody in */
        return;
    }
    if (f->msr & (CAN_INAK | CAN_SLAK)) {
        f->msr &= ~(CAN_INAK | CAN_SLAK | CAN_SLAKI);
        if (f->recovers > 1) {
            can_waits(c, n, (f->recovers - 1u) * CAN_IDLE_BITS);
            can_wire(p, c, n);
            can_tell(p, c, n);
            return;
        }
    }
    if (f->off) {
        f->off = false;
        f->tec = f->rec = 0;
    }
    f->recovers = 0;
    f->joined = true;
    can_wire(p, c, n);
    can_send(p, c, n);
    can_tell(p, c, n);
}

static nh_out can_out(chip *c, int n, int signal) {
    (void)c;
    (void)n;
    return signal == SIG_TX ? NH_HIGH : NH_Z;
}

static void can_in(nh_part *p, chip *c, int n, int signal, bool high) {
    (void)signal;
    (void)high;
    can_wire(p, c, n);
}

static void can_clock(nh_part *p, chip *c, int n) {
    bxcan *f = &c->can[n];
    uint64_t clock = block_on(c, can_blocks[n]) ? can_clock_fs(c, n) : 0;
    if (clock == f->clock)
        return;
    f->clock = clock;
    f->told = 0;
    if (!(f->msr & (CAN_INAK | CAN_SLAK))) {
        nh_fault(p, "the clock of %s changes while it takes part in the bus", CAN_NAME);
        can_leave(p, c, n);
        if (clock)
            can_waits(c, n, CAN_IDLE_BITS);
    }
    can_wire(p, c, n);
}

/* --------------------------------------------------------------- registers */

/* The reset by software (RESET in MCR) leaves the rest alone, says RM 32.9.2. */
static void can_begins(nh_part *p, chip *c, int n) {
    bxcan *f = &c->can[n];
    can_leave(p, c, n);
    f->mcr = BIT(16) | CAN_SLEEP;
    f->msr = CAN_SLAK;
    memset(f->rx, 0, sizeof f->rx);
    f->told = 0;
}

static void can_reset(nh_part *p, chip *c, int n) {
    bxcan *f = &c->can[n];
    can_leave(p, c, n);
    uint8_t calls = f->calls;
    *f = (bxcan){.calls = calls, .btr = 0x01230000};
    can_begins(p, c, n);
    f->clock = block_on(c, can_blocks[n]) ? can_clock_fs(c, n) : 0;
    if (n == 0)
        c->filters = (can_filters){.fmr = 0x2a1c0e01};
    can_wire(p, c, n);
    can_tell(p, c, n);
    pad_out(p, c, can_blocks[n], SIG_TX);
}

/* RM 32.9.2: flags of the mailboxes, which are free, which one is next */
static uint32_t can_tsr(const bxcan *f) {
    uint32_t v = f->tsr | (uint32_t)(~f->pending & 7) << 26;
    for (int i = 0; i < CAN_DEEP; i++)
        v |= f->aborts >> i & 1 ? CAN_ABRQ << 8 * i : 0;
    int last = can_pick(f, true), first = can_pick(f, false), next = 0;
    if (f->pending == 7)
        next = last;
    else
        while (f->pending >> next & 1)
            next++;
    return v | (uint32_t)next << 24 | (last != first ? BIT(29 + last) : 0);
}

static uint32_t *can_filter(can_filters *f, uint32_t reg) {
    return reg >= CAN_BANK && reg < CAN_BANKS_END ? &f->bank[(reg - CAN_BANK) / 8][reg >> 2 & 1]
           : reg == CAN_FMR                       ? &f->fmr
           : reg == CAN_FM1R                      ? &f->fm
           : reg == CAN_FS1R                      ? &f->fs
           : reg == CAN_FFA1R                     ? &f->ffa
           : reg == CAN_FA1R                      ? &f->fa
                                                  : NULL;
}

static uint32_t can_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    bxcan *f = &c->can[n];
    uint32_t v = 0, at = reg & 3;
    reg &= ~3u;
    stays(p, c, NEVER);
    if (reg >= CAN_TX && reg < CAN_RX) {
        v = f->tx[(reg - CAN_TX) / 16][reg >> 2 & 3];
    } else if (reg >= CAN_RX && reg < CAN_BOXES_END) {
        const can_fifo *q = &f->rx[(reg - CAN_RX) / 16];
        v = q->frame[q->get][reg >> 2 & 3];
    } else if (reg >= CAN_FMR) {
        const uint32_t *r = n ? NULL : can_filter(&c->filters, reg);
        if (r)
            v = *r;
        else
            no_register(p, CAN_NAME, reg);
    } else {
        switch (reg) {
        case CAN_MCR:
            v = f->mcr;
            break;
        case CAN_MSR:
            v = f->msr | (f->on_wire ? BIT(8) : 0) | (pad_seen(c, can_blocks[n], SIG_RX) ? 3u << 10 : 0);
            break;
        case CAN_TSR:
            v = can_tsr(f);
            break;
        case CAN_RF0R:
        case CAN_RF1R:
            v = f->rx[reg == CAN_RF1R].fill | f->rx[reg == CAN_RF1R].flags;
            break;
        case CAN_IER:
            v = f->ier;
            break;
        case CAN_ESR:
            v = can_state(f) | (uint32_t)f->lec << 4 | (f->tec & 0xffu) << 16 | (uint32_t)f->rec << 24;
            break;
        case CAN_BTR:
            v = f->btr;
            break;
        default:
            no_register(p, CAN_NAME, reg);
        }
    }
    return v >> 8 * at & lanes(bytes);
}

static void can_write_tsr(bxcan *f, uint32_t value) {
    for (int i = 0; i < CAN_DEEP; i++) {
        uint32_t part = value >> 8 * i & 0xff;
        f->tsr &= ~((part & CAN_RQCP ? CAN_RESULTS : part & CAN_RESULTS) << 8 * i);
        if (!(part & CAN_ABRQ) || !(f->pending >> i & 1))
            continue;
        if (f->on_wire == i + 1)
            f->aborts |= (uint8_t)BIT(i);
        else
            can_release(f, i, 0);
    }
}

static void can_write_box(nh_part *p, chip *c, int n, int box, int word, uint32_t value) {
    bxcan *f = &c->can[n];
    if (f->pending >> box & 1) {
        nh_fault(p, "mailbox %d of %s is written while it waits to be sent (RM 32.9.3)", box, CAN_NAME);
        return;
    }
    f->tx[box][word] = word == 1 ? value & 0xffff010f : value;
    if (word || !(value & CAN_TXRQ))
        return;
    f->tsr &= ~(CAN_RESULTS << 8 * box);
    f->pending |= (uint8_t)BIT(box);
    f->asked[box] = ++f->requests;
    can_send(p, c, n);
}

static void can_write_filter(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    can_filters *all = &c->filters;
    uint32_t *r = can_filter(all, reg);
    if (!r) {
        no_register(p, "CAN1", reg);
        return;
    }
    bool init = all->fmr & CAN_FINIT;
    if (reg >= CAN_BANK ? !init && (all->fa >> (reg - CAN_BANK) / 8 & 1)
                        : !init && (reg == CAN_FM1R || reg == CAN_FS1R || reg == CAN_FFA1R)) {
        nh_fault(p, "a filter of CAN1 is changed at offset 0x%03x while it is active, FINIT = 0 (RM 32.9.4)",
                 (unsigned)reg);
        return;
    }
    *r = reg == CAN_FMR ? 0x2a1c0000 | (value & 0x3f01) : reg >= CAN_BANK ? value : value & 0x0fffffff;
}

static void can_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    bxcan *f = &c->can[n];
    if (bytes != 4) {
        nh_fault(p, "a register of %s is written in parts (RM 32.9)", CAN_NAME);
        return;
    }
    if (reg >= CAN_TX && reg < CAN_RX) {
        can_write_box(p, c, n, (int)(reg - CAN_TX) / 16, reg >> 2 & 3, value);
    } else if (reg >= CAN_RX && reg < CAN_BOXES_END) {
        nh_fault(p, "a frame that %s has received is written, which does nothing (RM 32.9.3)", CAN_NAME);
    } else if (reg >= CAN_FMR && !n) {
        can_write_filter(p, c, reg, value);
    } else {
        switch (reg) {
        case CAN_MCR:
            if (value & CAN_TTCM)
                refuse(p, "time triggered CAN (TTCM in CAN_MCR)");
            if (value & CAN_RESET)
                can_begins(p, c, n);
            else
                f->mcr = value & (BIT(16) | 0x7f);
            can_mode(p, c, n);
            can_wire(p, c, n);
            break;
        case CAN_MSR:
            f->msr &= ~(value & (CAN_ERRI | CAN_WKUI | CAN_SLAKI));
            break;
        case CAN_TSR:
            can_write_tsr(f, value);
            break;
        case CAN_RF0R:
        case CAN_RF1R: {
            can_fifo *q = &f->rx[reg == CAN_RF1R];
            q->flags &= (uint8_t)~value;
            if ((value & CAN_RFOM) && q->fill) {
                q->fill--;
                q->get = (uint8_t)((q->get + 1) % CAN_DEEP);
            }
            break;
        }
        case CAN_IER:
            f->ier = value & 0x38f7f;
            break;
        case CAN_ESR:
            f->lec = value >> 4 & 7;
            break;
        case CAN_BTR:
            if (f->msr & CAN_INAK)
                f->btr = value & 0xc37f03ff;
            else
                nh_fault(p, "%s_BTR is written outside the initialization mode (RM 32.9.1)", CAN_NAME);
            break;
        default:
            no_register(p, CAN_NAME, reg);
        }
    }
    can_tell(p, c, n);
}

static const block_kind can_kind = {
    .read = can_read,
    .write = can_write,
    .reset = can_reset,
    .clock = can_clock,
    .out = can_out,
    .in = can_in,
    .idle = BIT(SIG_RX),
};
