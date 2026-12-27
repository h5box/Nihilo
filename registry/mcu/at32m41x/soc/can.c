/* can.c - CAN1 (RM chapter 22): a transmit buffer that goes first and three that wait behind it, six receive buffers,
 * sixteen filters, error counters, bus-off, listening only, loop back, and on an AT32M416 frames of CAN FD.
 *
 * Frames are messages: the runtime settles who goes first and what a frame meets. So the model does not know when a
 * frame of its own has begun. It counts as begun once it is handed over: one that is aborted later still goes out, and
 * a more urgent one waits for it. For the same reason ALIF never comes, no attempt counts as lost to another node, and
 * what an error was is a guess, see can_error().
 *
 * RM table 22-10 says that a flag is set while its interrupt is enabled. Artery's example communication_mode waits for
 * TPIF without that: here flags do not depend on CAN_INTEN.
 *
 * Left out and refused: time triggered communication, time stamps, storing frames with errors (RBALL). ESI is not
 * carried: it is received as 0. */

enum {
    CAN_TNCFG = 0x00,
    CAN_ACTIME = 0x04,
    CAN_FDTIME = 0x08,
    CAN_LBTCFG = 0x10,
    CAN_STS = 0x14,
    CAN_TSTAT = 0x1c,
    CAN_TTS = 0x20,
    CAN_CTRLSTAT = 0x28,
    CAN_ERR = 0x2c,
    CAN_REFMSG = 0x30,
    CAN_TTCFG = 0x34,
    CAN_TTTRIG = 0x38,
    CAN_ACFCTRL = 0x44,
    CAN_FCID = 0x48,
    CAN_FMID = 0x58,
    CAN_ACF_END = 0x68,
    CAN_RBUF = 0x70,
    CAN_RBUF_END = 0xcc,
    CAN_TBUF = 0xcc,
    CAN_TBUF_END = 0x11c,
    CAN_LLCFORMAT = 0x124,
    CAN_LLCSIZE = 0x128,
    CAN_INTEN = 0x140,
};
/* CTRLSTAT */
#define CAN_BUSOFF BIT(0)
#define CAN_LBMI BIT(5)
#define CAN_LBME BIT(6)
#define CAN_RESET BIT(7)
#define CAN_TSA BIT(8)
#define CAN_TSALL BIT(9)
#define CAN_TSONE BIT(10)
#define CAN_TPA BIT(11)
#define CAN_TPE BIT(12)
#define CAN_STBY BIT(13)
#define CAN_LOM BIT(14)
#define CAN_TBSEL BIT(15)
#define CAN_TSMODE BIT(21)
#define CAN_TSNEXT BIT(22)
#define CAN_FD_ISO BIT(23)
#define CAN_RBALL BIT(27)
#define CAN_RREL BIT(28)
#define CAN_ROM BIT(30)
#define CAN_SACK BIT(31)
#define CAN_KEPT                                                                                                       \
    (CAN_LBMI | CAN_LBME | CAN_RESET | CAN_STBY | CAN_LOM | CAN_TBSEL | BIT(20) | CAN_TSMODE | CAN_FD_ISO | CAN_ROM |  \
     CAN_SACK)
/* What RESET holds at 0, RM table 22-8 */
#define CAN_HELD (CAN_LBMI | CAN_LBME | CAN_TBSEL | CAN_SACK)
/* STS, and in the same order INTEN */
#define CAN_AIF BIT(0)
#define CAN_EIF BIT(1)
#define CAN_TSIF BIT(2)
#define CAN_TPIF BIT(3)
#define CAN_RAFIF BIT(4)
#define CAN_RFIF BIT(5)
#define CAN_ROIF BIT(6)
#define CAN_RIF BIT(7)
#define CAN_BEIF BIT(8)
#define CAN_EPIF BIT(10)
/* The second word of a frame: RM table 22-1 */
#define CAN_IDE BIT(16)
#define CAN_FDF BIT(17)
#define CAN_BRS BIT(18)
#define CAN_RMF BIT(20)
#define CAN_LBF BIT(28)

enum { KOER_BIT = 1, KOER_FORM = 2, KOER_STUFF = 3, KOER_ACK = 4 };
enum { TSTAT_ONGOING = 1, TSTAT_TRANSMITTED = 3, TSTAT_ABORTED = 4, TSTAT_DISTURBED = 5, TSTAT_REJECTED = 6 };
/* Bits: 11 recessive ones end the wait for the bus, 128 times as many the state bus-off (RM 22.3.8). */
enum { CAN_IDLE_BITS = 11, CAN_RECOVERY = 128 };
enum { CAN_PRIMARY = 1 }; /* in `on_wire`; the three others follow */

static const uint8_t can_lengths[16] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64};

/* RM 4.3.14 */
static uint64_t can_clock_fs(const chip *c) {
    uint32_t from = c->rcc.picks >> 24 & 3;
    if (!block_on(c, B_CAN1))
        return 0;
    return from == 0   ? (c->rcc.cr & HSERDY ? c->rcc.period[O_HSE] : 0)
           : from == 1 ? (c->rcc.cr & PLLRDY ? c->rcc.period[O_PLL] : 0)
           : from == 2 ? c->rcc.hclk * bus_cycles(c, B_CAN1)
                       : 0;
}
static uint32_t can_bit_ps(const chip *c, uint32_t quanta) {
    return (uint32_t)((can_clock_fs(c) * ((c->can.lbtcfg & 31) + 1) * quanta + 500) / 1000);
}
static uint32_t can_slow(const chip *c) {
    return can_bit_ps(c, (c->can.actime & 0x1ff) + 2 + (c->can.actime >> 16 & 0x7f) + 1);
}
static uint32_t can_fast(const chip *c) {
    return can_bit_ps(c, (c->can.fdtime & 0xff) + 2 + (c->can.fdtime >> 16 & 0x7f) + 1);
}

static bool can_passive(const can *f) {
    return f->tec > 127 || f->rec > 127;
}
static bool can_warned(const can *f) {
    uint32_t limit = ((f->err & 15) + 1) * 8;
    return f->tec >= limit || f->rec >= limit;
}

/* RM figures 22-4 to 22-7 */
static void can_tell(nh_part *p, chip *c) {
    static const struct {
        uint8_t irq;
        uint16_t flags;
    } lines[] = {{IRQ_CAN1_TX, 0x20d}, {IRQ_CAN1_RX, 0xf0}, {IRQ_CAN1_STAT, 0x3800}, {IRQ_CAN1_ERR, 0x502}};
    can *f = &c->can;
    for (uint32_t i = 0; i < 4; i++) {
        bool calls = f->sts & f->inten & lines[i].flags;
        if (calls != (f->calls >> i & 1))
            irq_line(p, c, lines[i].irq, calls);
        f->calls = (uint8_t)((f->calls & ~BIT(i)) | (uint32_t)calls << i);
    }
}

/* ------------------------------------------------------------ the counters */

/* The rules of ISO 11898-1, 12.1.4. A message does not say what went wrong with it, so of the errors that a node can
 * see the likeliest is shown, and a receiver never counts the 8 for having been the first to notice. */
static void can_error(can *f, uint32_t code, bool sending) {
    bool passive = can_passive(f), warned = can_warned(f);
    f->koer = (uint8_t)code;
    f->sts |= CAN_BEIF;
    if (f->ctrl & CAN_LOM || f->rop) /* RM 22.3.11.2 and 22.3.11.3 */
        return;
    if (!sending)
        f->rec = (uint8_t)(f->rec < 128 ? f->rec + 1 : 128);
    else if (code != KOER_ACK || !passive)
        f->tec = (uint16_t)(f->tec + 8);
    if (f->tec > 255)
        f->off = true;
    f->sts |= (passive != can_passive(f) ? CAN_EPIF : 0) | (warned != can_warned(f) || f->off ? CAN_EIF : 0);
}
static void can_well(can *f, bool sent) {
    bool passive = can_passive(f), warned = can_warned(f);
    if (f->ctrl & CAN_LOM || f->rop)
        return;
    if (sent)
        f->tec -= f->tec > 0;
    else
        f->rec = (uint8_t)(f->rec > 127 ? 120 : f->rec - (f->rec > 0));
    f->sts |= (passive != can_passive(f) ? CAN_EPIF : 0) | (warned != can_warned(f) ? CAN_EIF : 0);
}

/* --------------------------------------------------------------- receiving */

static uint32_t can_almost(const can *f) {
    uint32_t limit = f->err >> 4 & 15;
    return limit < 1 ? 1 : limit > CAN_RECEIVES ? CAN_RECEIVES : limit;
}

/* RM 22.3.1 and 22.3.2 */
static void can_accept(can *f, const nh_msg *m, bool own) {
    can_frame e = {.head = {m->flags & NH_EXTENDED ? m->id : m->id << 18, can_code(m->length)}};
    e.head[1] |= (m->flags & NH_EXTENDED ? CAN_IDE : 0) | (m->flags & NH_FD ? CAN_FDF : 0) |
                 (m->fast_ps ? CAN_BRS : 0) | (m->flags & NH_REMOTE ? CAN_RMF : 0) | (own ? CAN_LBF : 0);
    bool wanted = false;
    for (uint32_t i = 0; i < CAN_FILTERS && !wanted; i++) {
        wanted = f->acfctrl >> (16 + i) & 1;
        for (uint32_t k = 0; k < 3; k++)
            wanted = wanted && !((e.head[k] ^ f->code[i][k]) & ~f->mask[i][k]);
    }
    if (!wanted)
        return;
    if (f->fill == CAN_RECEIVES) {
        f->rov = true;
        f->sts |= CAN_ROIF;
        if (f->ctrl & CAN_ROM)
            return;
        f->get = (uint8_t)((f->get + 1) % CAN_RECEIVES); /* the oldest makes room */
        f->fill--;
    }
    for (uint32_t i = 0; i < m->length && !(m->flags & NH_REMOTE); i++)
        e.data[i / 4] |= (uint32_t)m->data[i] << 8 * (i & 3);
    f->rb[(f->get + f->fill) % CAN_RECEIVES] = e;
    f->fill++;
    f->sts |= CAN_RIF | (f->fill >= can_almost(f) ? CAN_RAFIF : 0) | (f->fill == CAN_RECEIVES ? CAN_RFIF : 0);
}

static void can_wire(nh_part *p, chip *c);
static void can_leave(nh_part *p, chip *c);
static void can_join(nh_part *p, chip *c);

static void can_heard(nh_part *p, chip *c, const nh_msg *m) {
    can *f = &c->can;
    if (f->ctrl & CAN_STBY) { /* RM 22.3.11.5: that something is on the bus ends it */
        f->ctrl &= ~CAN_STBY;
        pad_out(p, c, B_CAN1, SIG_STB);
    }
    if (!f->joined || (f->ctrl & CAN_LBMI))
        return;
    if (!(m->flags & NH_BAD)) {
        can_well(f, false);
        can_accept(f, m, false);
    } else if ((m->flags & NH_FD) && !IS_M416) {
        /* RM 22.1.5: it is one of those that let such a frame pass. The runtime knows only those that do not. */
        refuse(p, "a frame of CAN FD on the bus of an AT32M412, which ignores it, and here destroys it");
    } else {
        can_error(f, KOER_STUFF, false); /* the error flag of somebody else */
    }
    can_wire(p, c);
    can_tell(p, c);
}

/* ----------------------------------------------------------------- sending */

/* The order in which frames would win on the bus: RM on TSMODE */
static uint32_t can_rank(const can_frame *e) {
    bool extended = e->head[1] & CAN_IDE;
    return (e->head[0] & (extended ? 0x1fffffffu : 0x1ffc0000u)) << 1 | extended;
}

/* What goes next, as `on_wire` has it, or 0 */
static uint32_t can_next(const can *f) {
    if (f->primary)
        return CAN_PRIMARY;
    if (!f->fill_stb || !(f->all || f->one))
        return 0;
    uint32_t best = f->first;
    for (uint32_t i = 1; (f->ctrl & CAN_TSMODE) && i < f->fill_stb; i++) {
        uint32_t other = (f->first + i) % CAN_SECONDARIES;
        if (can_rank(&f->stb[other]) < can_rank(&f->stb[best]))
            best = other;
    }
    return CAN_PRIMARY + 1 + best;
}
static const can_frame *can_frame_of(const can *f, uint32_t which) {
    return which == CAN_PRIMARY ? &f->ptb : &f->stb[which - CAN_PRIMARY - 1];
}

static void can_tstat(can *f, const can_frame *e, uint32_t now, uint32_t final) {
    uint32_t handle = e->head[2] >> 24;
    f->tstat = (f->tstat & ~0xffffu) | now << 8 | handle;
    if (final)
        f->tstat = (f->tstat & 0xffff) | final << 24 | handle << 16;
}

/* One of the three is free again. Those in front of it move up. */
static void can_drop(can *f, uint32_t slot) {
    uint32_t k = (slot + CAN_SECONDARIES - f->first) % CAN_SECONDARIES;
    for (; k > 0; k--) {
        uint32_t to = (f->first + k) % CAN_SECONDARIES;
        f->stb[to] = f->stb[(to + CAN_SECONDARIES - 1) % CAN_SECONDARIES];
    }
    f->first = (uint8_t)((f->first + 1) % CAN_SECONDARIES);
    f->fill_stb--;
    f->next = false;
}

static bool can_may_send(const can *f) {
    return !f->rop && !(f->ctrl & (CAN_RESET | CAN_STBY)) && !((f->ctrl & CAN_LOM) && !(f->ctrl & CAN_LBME));
}

/* The buffer is done with, one way or the other. */
static void can_done(can *f, uint32_t which) {
    f->tried = 0;
    if (which == CAN_PRIMARY) {
        f->primary = false;
        f->sts |= CAN_TPIF;
        return;
    }
    can_drop(f, which - CAN_PRIMARY - 1);
    if (f->one || !f->fill_stb)
        f->sts |= CAN_TSIF;
    f->one = false;
    if (!f->fill_stb)
        f->all = false;
}

/* What is too fast is said where a frame begins: programs set their rates one after the other. */
static void can_rates(nh_part *p, const chip *c, const nh_msg *m) {
    uint64_t slow = can_slow(c), fast = can_fast(c);
    if (slow < 990000)
        nh_fault(p, "CAN1 runs at %.2f Mbit/s, but 1 Mbit/s is the most (RM 22.2.1)", 1e6 / (double)slow);
    if (m->fast_ps && fast < 123750)
        nh_fault(p, "CAN1 sends data at %.2f Mbit/s, but 8 Mbit/s is the most (DS 2.14.5)", 1e6 / (double)fast);
    if (m->fast_ps && fast > slow)
        nh_fault(p, "the data of a frame of CAN1 is slower than its beginning");
    if (m->fast_ps && (c->can.lbtcfg & 0xff00) && (c->can.lbtcfg & 31) > 1)
        nh_fault(p, "CAN1 compensates the delay of its transceiver with PRESC above 1 (RM 22.6.4)");
}

/* The next frame goes to the runtime, which waits until the bus is free. */
static void can_send(nh_part *p, chip *c) {
    can *f = &c->can;
    if (f->on_wire || !f->joined || !can_may_send(f))
        return;
    uint32_t next;
    while ((next = can_next(f))) {
        const uint32_t *h = can_frame_of(f, next)->head;
        if (!(h[1] & CAN_FDF) || (IS_M416 && !(h[1] & CAN_RMF)))
            break;
        nh_fault(p, IS_M416 ? "CAN1 rejects a remote frame of CAN FD: there is no such thing"
                            : "CAN1 of an AT32M412 rejects a frame of CAN FD, which only an AT32M416 sends");
        can_tstat(f, can_frame_of(f, next), 0, TSTAT_REJECTED);
        can_done(f, next);
    }
    if (!next)
        return;
    const can_frame *e = can_frame_of(f, next);
    bool fd = e->head[1] & CAN_FDF, extended = e->head[1] & CAN_IDE, remote = e->head[1] & CAN_RMF;
    nh_msg m = {.bit_ps = can_slow(c), .length = can_lengths[e->head[1] & 15]};
    m.id = extended ? e->head[0] & 0x1fffffff : e->head[0] >> 18 & 0x7ff;
    m.length = remote ? 0 : !fd && m.length > 8 ? 8 : m.length; /* RM 22.3.4 on remote frames */
    m.fast_ps = fd && (e->head[1] & CAN_BRS) ? can_fast(c) : 0;
    m.flags = (uint8_t)((extended ? NH_EXTENDED : 0) | (remote ? NH_REMOTE : 0) | (fd ? NH_FD : 0));
    for (uint32_t i = 0; i < m.length; i++)
        m.data[i] = (uint8_t)(e->data[i / 4] >> 8 * (i & 3));
    can_rates(p, c, &m);
    f->on_wire = (uint8_t)next;
    can_tstat(f, e, TSTAT_ONGOING, 0);
    if (f->ctrl & CAN_LBMI) {
        f->looped = m;
        wait_time(c, WAIT_CAN1, c->now + can_lasts(&m));
    } else if (talk_attached(c, TALK_CAN)) {
        nh_send(p, NH_CHIP_PORT + TALK_CAN, &m);
    } else {
        /* Without the pins it hears nothing of its first bit, and gives up after six of the error flag and eight of the
         * delimiter. */
        wait_time(c, WAIT_CAN1, c->now + 26 * (nh_time)m.bit_ps);
    }
}

/* What was to be aborted, once nothing of it is on the wire: RM 22.3.5 */
static void can_abort(can *f) {
    if (f->aborts_primary && f->on_wire != CAN_PRIMARY) {
        if (f->primary)
            f->sts |= CAN_AIF;
        f->tried = 0; /* RM 22.3.11.1: each request counts anew */
        f->primary = f->aborts_primary = false;
    }
    if (f->aborts_others && f->on_wire <= CAN_PRIMARY) {
        if (f->fill_stb && (f->one || f->all)) {
            f->sts |= CAN_AIF;
            f->tried = 0;
            if (f->all)
                f->first = f->fill_stb = 0, f->next = false;
            else
                can_drop(f, f->first);
        }
        f->one = f->all = f->aborts_others = false;
    }
}

/* `m` is NULL if the frame has met nothing at all. */
static void can_sent(nh_part *p, chip *c, const nh_msg *m, bool good) {
    can *f = &c->can;
    if (!f->on_wire)
        return;
    uint32_t which = f->on_wire, limit = f->lbtcfg >> 28 & 7;
    const can_frame e = *can_frame_of(f, which);
    bool broken = !m || (m->flags & NH_BAD), loops = f->ctrl & (CAN_LBMI | CAN_LBME);
    bool alone = (f->ctrl & CAN_LBMI) || (f->ctrl & CAN_SACK && loops); /* it acknowledges itself */
    bool aborted = which == CAN_PRIMARY ? f->aborts_primary : f->aborts_others;
    f->on_wire = 0;
    if (good || (alone && !broken)) {
        can_well(f, true);
        can_tstat(f, &e, 0, TSTAT_TRANSMITTED);
        can_done(f, which);
        if (which == CAN_PRIMARY)
            f->aborts_primary = false;
        if (loops)
            can_accept(f, m, true);
    } else {
        /* What it sends does not come back: it reads recessive in its first bit. Else others have raised an error
         * flag. */
        can_error(f, broken ? KOER_BIT : KOER_ACK, true);
        f->tried++;
        bool ends = limit < 7 && f->tried > limit;
        can_tstat(f, &e, ends || aborted ? 0 : TSTAT_DISTURBED, aborted ? TSTAT_ABORTED : ends ? TSTAT_DISTURBED : 0);
        if (ends && !aborted)
            can_done(f, which);
        if (f->off) {
            can_leave(p, c);
            if (!f->noted)
                nh_note(p, "the CAN controller has left the bus after more than 255 errors while sending: is its "
                           "transceiver on, and "
                           "do all nodes use one bit rate?");
            f->noted = true;
            can_join(p, c);
        }
    }
    can_abort(f);
    can_wire(p, c);
    can_send(p, c);
    can_tell(p, c);
}

/* ------------------------------------------------------------------ the bus */

/* What it sends breaks off, and it hears nothing any more. */
static void can_leave(nh_part *p, chip *c) {
    can *f = &c->can;
    if (f->on_wire)
        talk_cut(p, c, TALK_CAN);
    f->on_wire = 0;
    f->joined = false;
    wait_time(c, WAIT_CAN1, NH_NEVER);
}

/* RESET = 0, or it has just gone off: it waits for a quiet bus. That the bus is quiet is taken for granted. */
static void can_join(nh_part *p, chip *c) {
    can *f = &c->can;
    if ((f->ctrl & CAN_RESET) || !can_clock_fs(c))
        return;
    f->told = 0;
    wait_time(c, WAIT_CAN1, c->now + (f->off ? CAN_RECOVERY : 1) * CAN_IDLE_BITS * (nh_time)can_slow(c));
    can_wire(p, c);
}

/* What the runtime has to know: pins, rates, whether it takes part */
static void can_wire(nh_part *p, chip *c) {
    can *f = &c->can;
    int tx = pin_with(c, B_CAN1, SIG_TX), rx = pin_with(c, B_CAN1, SIG_RX);
    bool pins = tx != NH_NOWHERE && rx != NH_NOWHERE;
    if (talk_attach(p, c, TALK_CAN, pins ? NH_CAN : NH_NO_PORT, tx, rx, NH_NOWHERE)) {
        f->told = 0;
        if (f->on_wire && !(f->ctrl & CAN_LBMI))
            wait_time(c, WAIT_CAN1, c->now + 26 * (nh_time)can_slow(c));
    }
    if (!pins)
        return;
    bool hears = f->joined && !(f->ctrl & CAN_LBMI);
    uint8_t now = (uint8_t)(1 | hears << 1 | !!(f->ctrl & CAN_LOM) << 2 | (can_passive(f) || f->rop) << 3);
    if (now == f->told)
        return;
    f->told = now;
    nh_msg as = {.bit_ps = can_slow(c), .fast_ps = IS_M416 ? can_fast(c) : 0, .flags = IS_M416 ? NH_FD : 0};
    as.flags |= (uint8_t)((f->ctrl & CAN_LOM ? NH_SILENT : 0) | (can_passive(f) || f->rop ? NH_PASSIVE : 0));
    nh_listen(p, NH_CHIP_PORT + TALK_CAN, hears && as.bit_ps ? &as : NULL);
}

static void can_due(nh_part *p, chip *c, int n) {
    (void)n;
    can *f = &c->can;
    if (f->on_wire) {
        nh_msg m = f->looped;
        if (f->ctrl & CAN_LBMI)
            can_sent(p, c, &m, true);
        else
            can_sent(p, c, NULL, false);
        return;
    }
    if (!pad_seen(c, B_CAN1, SIG_RX) && !(f->ctrl & CAN_LBMI)) { /* a bus that is held dominant lets nobody in */
        wait_time(c, WAIT_CAN1, c->now + CAN_IDLE_BITS * (nh_time)can_slow(c));
        return;
    }
    f->joined = true;
    if (f->off) {
        f->off = false;
        f->tec = f->rec = 0;
        f->sts |= CAN_EIF | CAN_EPIF; /* BUSOFF and EPASS have changed */
    }
    can_wire(p, c);
    can_send(p, c);
    can_tell(p, c);
}

static nh_out can_out(chip *c, int n, int signal) {
    (void)n;
    return signal == SIG_TX ? NH_HIGH : signal != SIG_STB ? NH_Z : c->can.ctrl & CAN_STBY ? NH_HIGH : NH_LOW;
}

static void can_in(nh_part *p, chip *c, int n, int signal, bool high) {
    (void)n;
    if (signal == SIG_RX && !high && (c->can.ctrl & CAN_STBY)) {
        c->can.ctrl &= ~CAN_STBY;
        pad_out(p, c, B_CAN1, SIG_STB);
    }
    can_wire(p, c);
}

static void can_clock(nh_part *p, chip *c, int n) {
    (void)n;
    can *f = &c->can;
    uint64_t clock = can_clock_fs(c);
    if (clock == f->clock)
        return;
    bool ran = f->clock;
    f->clock = clock;
    if (f->ctrl & CAN_RESET)
        return;
    bool held = c->rcc.reset[blocks[B_CAN1].bus] & clock_bits(B_CAN1); /* by CAN1RST, which ends all anyway */
    if (ran && !held)
        nh_fault(p, "the clock of CAN1 changes while it takes part in the bus");
    can_leave(p, c);
    can_join(p, c);
}

/* --------------------------------------------------------------- registers */

/* RESET = 1, RM table 22-8 */
static void can_begins(nh_part *p, chip *c) {
    can *f = &c->can;
    can_leave(p, c);
    f->ctrl &= ~CAN_HELD;
    f->lbtcfg |= 0x77000000;
    f->err = (f->err & 0xf0) | 0xb;
    f->sts &= CAN_EIF;
    f->tstat = 0;
    f->koer = f->tried = 0;
    f->fill = f->get = f->fill_stb = f->first = 0;
    f->primary = f->one = f->all = f->next = f->rov = f->aborts_primary = f->aborts_others = false;
    f->told = 0;
}

static void can_reset(nh_part *p, chip *c, int n) {
    (void)n;
    can *f = &c->can;
    can_leave(p, c);
    uint8_t calls = f->calls;
    *f = (can){.calls = calls, .actime = 0x05050008, .fdtime = 0x02020003, .ctrl = 0x00900080, .err = 0x10};
    f->acfctrl = 0x10000;
    f->tttrig = 0xffff0000;
    for (uint32_t i = 0; i < CAN_FILTERS; i++)
        for (uint32_t k = 0; k < 3; k++) {
            /* RM 22.3.1: only the first filter has values after a reset. */
            f->code[i][k] = i ? 0x9e3779b9u * (3 * i + k) : 0;
            f->mask[i][k] = i ? 0x7f4a7c15u * (3 * i + k) : ~0u;
        }
    can_begins(p, c);
    f->clock = can_clock_fs(c);
    can_wire(p, c);
    can_tell(p, c);
    pad_out(p, c, B_CAN1, SIG_TX);
    pad_out(p, c, B_CAN1, SIG_STB);
}

static uint32_t can_ctrlstat(const can *f) {
    uint32_t rstat = !f->fill ? 0 : f->fill == CAN_RECEIVES ? 3 : f->fill >= can_almost(f) ? 2 : 1;
    return f->ctrl | f->off |
           (f->all   ? CAN_TSALL
            : f->one ? CAN_TSONE
                     : 0) |
           (f->primary ? CAN_TPE : 0) | (f->aborts_primary ? CAN_TPA : 0) | (f->aborts_others ? CAN_TSA : 0) |
           (uint32_t)f->fill_stb << 16 | (f->fill_stb == CAN_SECONDARIES ? BIT(18) : 0) | (f->next ? CAN_TSNEXT : 0) |
           rstat << 24 | (f->rov ? BIT(29) : 0);
}

/* RM 22.7.33 */
static uint32_t can_llcsize(const can *f) {
    uint32_t code = f->llc & 15, bytes = f->llc & CAN_RMF ? 0 : f->llc & CAN_FDF || code < 8 ? can_lengths[code] : 8;
    return (16 + (bytes + 3) / 4 * 4) << 16 | bytes;
}

/* The words of a frame as they lie in a buffer: three, one that is not used, the data */
static uint32_t *can_word(can_frame *e, uint32_t reg) {
    return reg < 12 ? &e->head[reg / 4] : reg >= 16 && reg < 80 ? &e->data[(reg - 16) / 4] : NULL;
}

/* The buffer that CAN_TBUF is now */
static can_frame *can_filled(can *f) {
    return f->ctrl & CAN_TBSEL ? &f->stb[(f->first + f->fill_stb) % CAN_SECONDARIES] : &f->ptb;
}

static uint32_t can_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    can *f = &c->can;
    uint32_t v = 0, at = reg & 3, word = reg & ~3u, filter = f->acfctrl & 15;
    /* No fault: the loop of can_rxbuf_read() in Artery's own library becomes such reads when clang translates it. */
    if (bytes != 4 && word > CAN_ACFCTRL && word < CAN_TBUF_END && !f->in_parts) {
        f->in_parts = true;
        nh_note(p, "a frame or filter of CAN1 is read in parts, where the manual allows only whole words (RM 22.7)");
    }
    if (word >= CAN_RBUF && word < CAN_RBUF_END) {
        const uint32_t *r = f->fill ? can_word(&f->rb[f->get], word - CAN_RBUF) : NULL;
        return (r ? *r : 0) >> 8 * at & lanes(bytes);
    }
    if (word >= CAN_FCID && word < CAN_ACF_END) {
        const uint32_t *set = word < CAN_FMID ? f->code[filter] : f->mask[filter];
        uint32_t k = (word - (word < CAN_FMID ? CAN_FCID : CAN_FMID)) / 4;
        return (k < 3 ? set[k] : 0) >> 8 * at & lanes(bytes);
    }
    if (word >= CAN_TBUF && word < CAN_TBUF_END) { /* Artery's library writes its fields one after the other. */
        const uint32_t *t = can_word(can_filled(f), word - CAN_TBUF);
        return (t ? *t : 0) >> 8 * at & lanes(bytes);
    }
    switch (word) {
    case CAN_TNCFG:
        v = 0x02010807 | (f->rop ? BIT(17) : 0);
        break;
    case CAN_ACTIME:
        v = f->actime;
        break;
    case CAN_FDTIME:
        v = f->fdtime;
        break;
    case CAN_LBTCFG:
        v = f->lbtcfg;
        break;
    case CAN_STS:
        v = f->sts | (can_passive(f) || f->off ? BIT(30) : 0) | (can_warned(f) ? BIT(31) : 0);
        break;
    case CAN_TSTAT:
        v = f->tstat;
        break;
    case CAN_TTS:
    case CAN_REFMSG:
    case CAN_TTCFG:
        break;
    case CAN_CTRLSTAT:
        v = can_ctrlstat(f);
        break;
    case CAN_ERR:
        v = f->err | (uint32_t)f->koer << 13 | (uint32_t)f->rec << 16 | (uint32_t)(f->tec & 0xff) << 24;
        break;
    case CAN_TTTRIG:
        v = f->tttrig;
        break;
    case CAN_ACFCTRL:
        v = f->acfctrl;
        break;
    case CAN_LLCFORMAT:
        v = f->llc;
        break;
    case CAN_LLCSIZE:
        v = can_llcsize(f);
        break;
    case CAN_INTEN:
        v = f->inten;
        break;
    default:
        no_register(p, "CAN1", reg);
    }
    stays(p, c, NEVER);
    return v >> 8 * at & lanes(bytes);
}

/* RM 22.7.8. `value` holds only what is written, `touched` which bits that are. */
static void can_command(nh_part *p, chip *c, uint32_t value, uint32_t touched) {
    can *f = &c->can;
    uint32_t old = f->ctrl, now = (old & ~touched) | (value & CAN_KEPT), changed = old ^ now;
    bool sends = f->primary || f->one || f->all, starts = value & (CAN_TPE | CAN_TSONE | CAN_TSALL);
    if (value & CAN_RBALL)
        refuse(p, "receiving frames with errors (RBALL in CAN_CTRLSTAT)");
    if ((changed & CAN_FD_ISO) && !(old & CAN_RESET)) {
        nh_fault(p, "FD_ISO of CAN1 can only be changed while RESET = 1 (RM 22.7.8)");
        now ^= CAN_FD_ISO;
    }
    if ((changed & (CAN_LOM | CAN_LBME | CAN_LBMI)) && !(now & CAN_RESET) && (f->on_wire || starts)) {
        nh_fault(p, "LOM, LBME or LBMI of CAN1 is changed while a frame is sent (RM 22.7.8)");
        now = (now & ~(CAN_LOM | CAN_LBME | CAN_LBMI)) | (old & (CAN_LOM | CAN_LBME | CAN_LBMI));
    }
    if ((now & ~old & CAN_STBY) && sends)
        now &= ~CAN_STBY; /* RM: cannot be set */
    f->ctrl = now;
    if ((touched & CAN_RESET) && (now & CAN_RESET)) {
        can_begins(p, c);
    } else if (changed & CAN_RESET) {
        can_leave(p, c);
        can_join(p, c);
    }
    if ((changed & CAN_FD_ISO) && !(now & CAN_FD_ISO))
        refuse(p, "frames after the first draft of CAN FD (FD_ISO = 0 in CAN_CTRLSTAT)");
    if (value & CAN_BUSOFF) { /* a program that writes back what it has read does it as well */
        bool was = f->off;
        f->tec = f->rec = 0;
        f->off = false;
        if (was) {
            can_leave(p, c);
            can_join(p, c);
        }
    }
    if (now & CAN_RESET)
        return;
    if ((value & CAN_RREL) && f->fill) {
        f->get = (uint8_t)((f->get + 1) % CAN_RECEIVES);
        f->fill--;
    }
    if (value & CAN_RREL)
        f->rov = false;
    if ((value & CAN_TSNEXT) && (now & CAN_TBSEL)) {
        if (f->fill_stb == CAN_SECONDARIES)
            f->next = true;
        else if (++f->fill_stb == CAN_SECONDARIES)
            f->next = true; /* RM 22.3.6: until one is free */
    }
    if ((value & CAN_TPA) && f->primary)
        f->aborts_primary = true;
    if ((value & CAN_TSA) && (f->one || f->all || (value & CAN_TSALL))) {
        f->all = f->all || (value & CAN_TSALL); /* RM 22.3.5: both together empty it */
        f->aborts_others = true;
        value &= ~(CAN_TSALL | CAN_TSONE);
    }
    can_abort(f);
    if (starts && !can_may_send(f)) {
        nh_note(p, "CAN1 is asked to send while STBY, LOM or ROP keeps it from that (RM 22.7.8)");
        value &= ~(CAN_TPE | CAN_TSONE | CAN_TSALL);
    }
    if ((value & CAN_TPE) && !(value & CAN_TPA))
        f->primary = true;
    /* That nothing is sent from an empty buffer, and no flag comes, is an assumption. */
    if ((value & CAN_TSALL) && !f->one && f->fill_stb)
        f->all = true;
    else if ((value & CAN_TSONE) && !f->all && f->fill_stb)
        f->one = true;
}

static void can_write_frame(nh_part *p, can *f, uint32_t reg, uint32_t value) {
    bool others = f->ctrl & CAN_TBSEL;
    if (others ? f->fill_stb == CAN_SECONDARIES : f->primary) {
        nh_fault(p, "CAN_TBUF is written while %s (RM 22.3.4)",
                 others ? "none of the secondary buffers is free" : "the primary buffer waits to be sent");
        return;
    }
    uint32_t *to = can_word(can_filled(f), reg);
    if (to)
        *to = value;
    if (reg == 0 && value >> 31)
        refuse(p, "the time stamp of a frame that is sent (TTSEN)");
}

/* Bits that can be written: RM 22.7.2 to 22.7.4 */
static void can_configure(nh_part *p, can *f, uint32_t *r, uint32_t bits, uint32_t value, uint32_t touched) {
    uint32_t now = (*r & ~(touched & bits)) | (value & bits);
    if (now != *r && !(f->ctrl & CAN_RESET))
        nh_fault(p, "the bit times and filters of CAN1 can only be written while RESET = 1 (RM table 22-8)");
    else
        *r = now;
}

static void can_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    can *f = &c->can;
    uint32_t at = 8 * (reg & 3), touched = lanes(bytes) << at, word = reg & ~3u, filter = f->acfctrl & 15;
    value = (value << at) & touched;
    if (bytes != 4 && word > CAN_ACFCTRL && word < CAN_TBUF_END) {
        nh_fault(p, "a frame or filter of CAN1 is written in parts (RM 22.7)");
        return;
    }
    if (word >= CAN_TBUF && word < CAN_TBUF_END) {
        can_write_frame(p, f, word - CAN_TBUF, value);
        return;
    }
    if (word >= CAN_FCID && word < CAN_ACF_END) {
        uint32_t k = (word - (word < CAN_FMID ? CAN_FCID : CAN_FMID)) / 4;
        if (k < 3)
            can_configure(p, f, word < CAN_FMID ? &f->code[filter][k] : &f->mask[filter][k], ~0u, value, touched);
        return;
    }
    switch (word) {
    case CAN_TNCFG:
        if (value & BIT(24))
            refuse(p, "the time stamps of CAN1 (TSEN in CAN_TNCFG)");
        if ((touched & BIT(17)) && f->rop != !!(value & BIT(17))) {
            if (f->on_wire)
                nh_fault(p, "ROP of CAN1 is changed while a frame is sent (RM 22.7.1)");
            else
                f->rop = value & BIT(17);
        }
        break;
    case CAN_ACTIME:
        can_configure(p, f, &f->actime, 0x7f7f01ff, value, touched);
        break;
    case CAN_FDTIME:
        can_configure(p, f, &f->fdtime, 0x7f7f00ff, value, touched);
        break;
    case CAN_LBTCFG:
        can_configure(p, f, &f->lbtcfg, 0xff1f, value, touched);
        if (!(f->ctrl & CAN_RESET))
            f->lbtcfg = (f->lbtcfg & ~(touched & 0x77000000)) | (value & 0x77000000);
        break;
    case CAN_STS:
        f->sts &= ~value;
        break;
    case CAN_CTRLSTAT:
        can_command(p, c, value, touched);
        pad_out(p, c, B_CAN1, SIG_STB);
        break;
    case CAN_ERR: {
        uint32_t bits = touched & (f->ctrl & CAN_RESET ? 0xf0 : 0xff);
        f->err = (uint8_t)((f->err & ~bits) | (value & bits));
        break;
    }
    case CAN_REFMSG:
    case CAN_TTCFG:
        if (value)
            refuse(p, "time triggered CAN (CAN_REFMSG, CAN_TTCFG)");
        break;
    case CAN_TTTRIG:
        f->tttrig = (f->tttrig & ~touched) | value;
        break;
    case CAN_ACFCTRL:
        f->acfctrl = (f->acfctrl & ~touched) | (value & 0xffff000f);
        break;
    case CAN_LLCFORMAT:
        f->llc = ((f->llc & ~touched) | value) & (15 | CAN_FDF | CAN_RMF);
        break;
    case CAN_INTEN:
        f->inten = (f->inten & ~touched) | (value & 0x3fff);
        break;
    case CAN_TSTAT:
    case CAN_TTS:
    case CAN_LLCSIZE:
        break;
    default:
        no_register(p, "CAN1", reg);
    }
    can_wire(p, c);
    can_send(p, c);
    can_tell(p, c);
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
