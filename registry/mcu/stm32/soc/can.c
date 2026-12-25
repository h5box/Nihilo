/* can.c - FDCAN with its message RAM (RM chapter 44, an M_CAN): filters, two FIFOs for receiving, a
 * FIFO or a queue for sending, events, error counters, bus-off, loop-back over the wire.
 *
 * Frames are messages: the runtime settles who goes first and what a frame meets. So the model does
 * not know when a frame of its own has begun. It counts as begun once it is handed over: a request
 * that is cancelled later still goes out, and a more urgent frame waits for it. For the same reason
 * ACT never says that a receiver is active, and what an error was is a guess, see can_error().
 *
 * Left out and refused: time stamps and the timeout counter, internal loop-back, restricted operation,
 * clock stop, frames after the first draft of CAN FD (NISO). ESI is not carried:
 * it is received as 0. TDCV shows the offset alone, without the delay of the transceiver. */

enum {
    CAN_CREL = 0x00,
    CAN_ENDN = 0x04,
    CAN_DBTP = 0x0c,
    CAN_TEST = 0x10,
    CAN_RWD = 0x14,
    CAN_CCCR = 0x18,
    CAN_NBTP = 0x1c,
    CAN_TSCC = 0x20,
    CAN_TSCV = 0x24,
    CAN_TOCC = 0x28,
    CAN_TOCV = 0x2c,
    CAN_ECR = 0x40,
    CAN_PSR = 0x44,
    CAN_TDCR = 0x48,
    CAN_IR = 0x50,
    CAN_IE = 0x54,
    CAN_ILS = 0x58,
    CAN_ILE = 0x5c,
    CAN_RXGFC = 0x80,
    CAN_XIDAM = 0x84,
    CAN_HPMS = 0x88,
    CAN_RXF0S = 0x90,
    CAN_RXF0A = 0x94,
    CAN_RXF1S = 0x98,
    CAN_RXF1A = 0x9c,
    CAN_TXBC = 0xc0,
    CAN_TXFQS = 0xc4,
    CAN_TXBRP = 0xc8,
    CAN_TXBAR = 0xcc,
    CAN_TXBCR = 0xd0,
    CAN_TXBTO = 0xd4,
    CAN_TXBCF = 0xd8,
    CAN_TXBTIE = 0xdc,
    CAN_TXBCIE = 0xe0,
    CAN_TXEFS = 0xe4,
    CAN_TXEFA = 0xe8,
    CAN_CKDIV = 0x100,
};
/* CCCR */
#define CAN_INIT BIT(0)
#define CAN_CCE BIT(1)
#define CAN_MON BIT(5)
#define CAN_DAR BIT(6)
#define CAN_TESTS BIT(7)
#define CAN_FDOE BIT(8)
#define CAN_BRSE BIT(9)
#define CAN_TXP BIT(14)
#define CAN_CCCR_REFUSED (BIT(2) | BIT(4) | BIT(15)) /* ASM, CSR, NISO */
#define CAN_CCCR_BITS 0xf3f7u
/* TEST */
#define CAN_LBCK BIT(4)
/* IR */
#define IR_FIFO(k) (3 * (k)) /* the first of new, full, lost */
#define IR_HPM BIT(6)
#define IR_TC BIT(7)
#define IR_TCF BIT(8)
#define IR_TFE BIT(9)
#define IR_TEFN BIT(10)
#define IR_TEFF BIT(11)
#define IR_TEFL BIT(12)
#define IR_ELO BIT(16)
#define IR_EP BIT(17)
#define IR_EW BIT(18)
#define IR_BO BIT(19)
#define IR_PEA BIT(21)
/* The last error, table of LEC */
enum { LEC_NONE = 0, LEC_STUFF = 1, LEC_FORM = 2, LEC_ACK = 3, LEC_BIT1 = 4, LEC_BIT0 = 5, LEC_SAME = 7 };
/* The first word of an element, and the second one */
#define CAN_XTD BIT(30)
#define CAN_RTR BIT(29)
#define CAN_FDF BIT(21)
#define CAN_BRS BIT(20)
#define CAN_EFC BIT(23)

/* Where the parts of the message RAM begin, in words: figure 670 */
enum { RAM_STANDARD = 0, RAM_EXTENDED = 28, RAM_RX = 44, RAM_EVENTS = 152, RAM_TX = 158, CAN_ELEMENT = 18 };

/* Bits: 11 recessive ones end the wait for the bus. ISO 11898-1 counts 128 times eleven of them until a
 * node that was off may talk again; RM 44.4.13 says 129. */
enum { CAN_IDLE_BITS = 11, CAN_RECOVERY = 129 };

/* Where they stand among the blocks, the interrupts and the alarms: one behind the other */
static int can_irq(int n) {
#ifdef CHIP_IS_BIG
    if (n)
        return IRQ_FDCAN2_IT0 + 2 * (n - 1);
#endif
    return IRQ_FDCAN1_IT0 + 2 * n;
}
static const char *const can_name[] = {"FDCAN1", "FDCAN2", "FDCAN3"};

static uint64_t can_quantum(const chip *c, int n) {
    uint32_t div = c->comms.can[0].ckdiv; /* RM 44.4.37: one for all */
    return kernel_fs(c, B_FDCAN1 + n) * (div ? 2 * div : 1);
}
static uint32_t can_bit_ps(uint64_t quantum, uint32_t prescaler, uint32_t quanta) {
    return (uint32_t)((quantum * prescaler * quanta + 500) / 1000);
}
static uint32_t can_slow(const chip *c, int n) {
    uint32_t r = c->comms.can[n].nbtp;
    return can_bit_ps(can_quantum(c, n), (r >> 16 & 0x1ff) + 1, (r >> 8 & 0xff) + (r & 0x7f) + 3);
}
static uint32_t can_fast(const chip *c, int n) {
    uint32_t r = c->comms.can[n].dbtp;
    return can_bit_ps(can_quantum(c, n), (r >> 16 & 31) + 1, (r >> 8 & 31) + (r >> 4 & 15) + 3);
}

static bool can_passive(const fdcan *f) {
    return f->tec > 127 || f->rec > 127;
}
static bool can_changeable(const fdcan *f) {
    return (f->cccr & (CAN_INIT | CAN_CCE)) == (CAN_INIT | CAN_CCE);
}
static bool can_loops(const fdcan *f) {
    return f->test & CAN_LBCK;
}

static void can_tell(nh_part *p, chip *c, int n) {
    static const uint32_t groups[] = {0x7, 0x38, 0x1c0, 0x1e00, 0xe000, 0x30000, 0xfc0000}; /* RM 44.4.17 */
    fdcan *f = &c->comms.can[n];
    uint32_t calls = 0;
    for (uint32_t i = 0; i < sizeof groups / sizeof *groups; i++)
        if (f->ir & f->ie & groups[i])
            calls |= 1u << (f->ils >> i & 1);
    calls &= f->ile;
    uint32_t changed = calls ^ f->calls;
    f->calls = (uint8_t)calls;
    if (changed & 1)
        irq_line(p, c, can_irq(n), calls & 1);
    if (changed & 2)
        irq_line(p, c, can_irq(n) + 1, calls & 2);
}

static void can_wire(nh_part *p, chip *c, int n);
static void can_leave(nh_part *p, chip *c, int n);

/* ------------------------------------------------------------ the counters */

/* EW, EP and BO in PSR, and their flags, which come with every change */
static uint32_t can_state(const fdcan *f) {
    return (can_passive(f) ? BIT(5) : 0) | (f->tec > 95 || f->rec > 95 ? BIT(6) : 0) | (f->off ? BIT(7) : 0);
}
static void can_counted(fdcan *f, uint32_t before) {
    uint32_t changed = before ^ can_state(f);
    f->ir |= (changed & BIT(5) ? IR_EP : 0) | (changed & BIT(6) ? IR_EW : 0) | (changed & BIT(7) ? IR_BO : 0);
}

/* The rules of ISO 11898-1, 12.1.4. A message does not say what went wrong with it, so of the errors
 * that a node can see the likeliest is shown, and a receiver never counts the 8 for having been the
 * first to notice. */
static void can_error(fdcan *f, uint8_t code, bool sending) {
    uint32_t before = can_state(f), tec = f->tec, rec = f->rec;
    f->lec = code;
    f->ir |= IR_PEA;
    if (!sending)
        f->rec = (uint8_t)(f->rec < 128 ? f->rec + 1 : 128);
    else if (code != LEC_ACK || !can_passive(f))
        f->tec = (uint16_t)(f->tec + 8);
    if (f->tec != tec || f->rec != rec) {
        if (f->cel == 0xff)
            f->ir |= IR_ELO;
        else
            f->cel++;
    }
    if (f->tec > 255) {
        f->off = true;
        f->cccr |= CAN_INIT;
    }
    can_counted(f, before);
}
static void can_well(fdcan *f, bool sent, bool fast) {
    uint32_t before = can_state(f);
    if (sent)
        f->tec -= f->tec > 0;
    else
        f->rec = (uint8_t)(f->rec > 127 ? 127 : f->rec - (f->rec > 0)); /* 119 to 127 in the standard */
    f->lec = LEC_NONE;
    if (fast)
        f->dlec = LEC_NONE;
    can_counted(f, before);
}

/* --------------------------------------------------------------- receiving */

static const uint8_t can_lengths[16] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64};

static void can_store(fdcan *f, int k, const nh_msg *m, int filter) {
    can_fifo *q = &f->rx[k];
    if (q->fill == CAN_DEEP) {
        if (!(f->rxgfc & BIT(9 - k))) {
            f->ir |= 4u << IR_FIFO(k);
            return;
        }
        q->get = (uint8_t)((q->get + 1) % CAN_DEEP); /* the oldest makes room */
        q->fill--;
    }
    uint32_t code = 0;
    while (can_lengths[code] < m->length)
        code++;
    uint32_t *e = &f->ram[RAM_RX + (k * CAN_DEEP + q->put) * CAN_ELEMENT];
    e[0] = m->flags & NH_EXTENDED ? CAN_XTD | m->id : m->id << 18;
    e[0] |= m->flags & NH_REMOTE ? CAN_RTR : 0;
    e[1] = code << 16 | (m->flags & NH_FD ? CAN_FDF : 0) | (m->fast_ps ? CAN_BRS : 0);
    e[1] |= filter < 0 ? BIT(31) : (uint32_t)filter << 24;
    if (!(m->flags & NH_REMOTE))
        for (uint32_t i = 0; i < m->length; i++)
            e[2 + i / 4] = merged(e[2 + i / 4], m->data[i], i & 3, 1);
    f->stored = q->put;
    q->put = (uint8_t)((q->put + 1) % CAN_DEEP);
    q->fill++;
    f->ir |= (q->fill == CAN_DEEP ? 3u : 1u) << IR_FIFO(k);
}

/* What a filter does with a frame, SFEC and EFEC: 0 if it does not match */
static uint32_t can_standard(const fdcan *f, uint32_t i, uint32_t id) {
    uint32_t e = f->ram[RAM_STANDARD + i], a = e >> 16 & 0x7ff, b = e & 0x7ff, type = e >> 30;
    bool match = type == 0 ? id >= a && id <= b : type == 1 ? id == a || id == b : type == 2 && !((id ^ a) & b);
    return match ? e >> 27 & 7 : 0;
}
static uint32_t can_extended(const fdcan *f, uint32_t i, uint32_t id) {
    const uint32_t *e = &f->ram[RAM_EXTENDED + 2 * i];
    uint32_t a = e[0] & 0x1fffffff, b = e[1] & 0x1fffffff, type = e[1] >> 30;
    if (type != 3)
        id &= f->xidam;
    bool match = type == 1 ? id == a || id == b : type == 2 ? !((id ^ a) & b) : id >= a && id <= b;
    return match ? e[0] >> 29 : 0;
}

/* Figures 671 and 672 */
static void can_accept(fdcan *f, const nh_msg *m) {
    bool extended = m->flags & NH_EXTENDED;
    if ((m->flags & NH_REMOTE) && (f->rxgfc & (extended ? BIT(0) : BIT(1))))
        return;
    uint32_t count = extended ? f->rxgfc >> 24 & 15 : f->rxgfc >> 16 & 31, most = extended ? 8 : 28;
    for (uint32_t i = 0; i < (count < most ? count : most); i++) {
        uint32_t what = extended ? can_extended(f, i, m->id) : can_standard(f, i, m->id);
        if (!what || what == 7)
            continue;
        uint32_t lost = f->ir & (BIT(2) | BIT(5)), into = what & 3; /* 1 and 2 are the FIFOs, 3 rejects */
        if (into == 1 || into == 2) {
            f->ir &= ~lost;
            can_store(f, (int)into - 1, m, (int)i);
        }
        if (what & 4) {
            f->ir |= IR_HPM;
            uint32_t where = !into ? 0 : f->ir & (BIT(2) | BIT(5)) ? 1 : into + 1;
            f->hpms = (extended ? BIT(15) : 0) | i << 8 | where << 6 | (where > 1 ? f->stored : 0);
        }
        f->ir |= lost;
        return;
    }
    uint32_t others = f->rxgfc >> (extended ? 2 : 4) & 3;
    if (others < 2)
        can_store(f, (int)others, m, -1);
}

static void can_heard(nh_part *p, chip *c, int n, const nh_msg *m) {
    fdcan *f = &c->comms.can[n];
    if (!f->joined || can_loops(f))
        return;
    if (m->flags & NH_BAD) {
        bool unknown = (m->flags & NH_FD) && !(f->cccr & CAN_FDOE);
        can_error(f, unknown ? LEC_FORM : LEC_STUFF, false); /* STUFF: the error flag of somebody else */
    } else {
        can_well(f, false, m->fast_ps);
        if (m->flags & NH_FD) {
            f->got_fd = true;
            f->got_fast = m->fast_ps;
        }
        can_accept(f, m);
    }
    can_wire(p, c, n);
    can_tell(p, c, n);
}

/* ----------------------------------------------------------------- sending */

/* RM 44.3.6, "Tx queue": lower identifiers go first; standard ones are compared with the upper bits of
 * extended ones, and win over them, as they do on the bus. */
static uint32_t can_rank(const fdcan *f, uint32_t i) {
    uint32_t e = f->ram[RAM_TX + i * CAN_ELEMENT];
    return (e & 0x1fffffff & (e & CAN_XTD ? ~0u : ~0x3ffffu)) << 1 | !!(e & CAN_XTD);
}

static int can_next(const fdcan *f) {
    if (!f->pending)
        return -1;
    if (!(f->txbc & BIT(24)))
        return f->tx_get;
    int best = -1;
    for (uint32_t i = 0; i < CAN_DEEP; i++)
        if ((f->pending >> i & 1) && (best < 0 || can_rank(f, i) < can_rank(f, (uint32_t)best)))
            best = (int)i;
    return best;
}

/* The next frame goes to the runtime, which waits until the bus is free. */
static void can_send(nh_part *p, chip *c, int n) {
    fdcan *f = &c->comms.can[n];
    if (f->on_wire || f->pauses || !f->joined || (f->cccr & CAN_MON))
        return;
    int next = can_next(f);
    if (next < 0)
        return;
    const uint32_t *e = &f->ram[RAM_TX + next * CAN_ELEMENT];
    bool fd = (f->cccr & CAN_FDOE) && (e[1] & CAN_FDF) && !(e[0] & CAN_RTR);
    nh_msg m = {.bit_ps = can_slow(c, n)};
    m.id = e[0] & CAN_XTD ? e[0] & 0x1fffffff : e[0] >> 18 & 0x7ff;
    m.length = can_lengths[e[1] >> 16 & 15];
    if (!fd && m.length > 8)
        m.length = 8;
    if (fd && (f->cccr & CAN_BRSE) && (e[1] & CAN_BRS))
        m.fast_ps = can_fast(c, n);
    m.flags = (uint8_t)((e[0] & CAN_XTD ? NH_EXTENDED : 0) | (e[0] & CAN_RTR ? NH_REMOTE : 0) | (fd ? NH_FD : 0));
    if (!(e[0] & CAN_RTR))
        for (uint32_t i = 0; i < m.length; i++)
            m.data[i] = (uint8_t)(e[2 + i / 4] >> 8 * (i & 3));
    f->on_wire = (uint8_t)(next + 1);
    if (talk_attached(c, TALK_CAN + n)) {
        nh_send(p, NH_CHIP_PORT + TALK_CAN + n, &m);
        return;
    }
    /* Without the pins it hears nothing of its first bit, and gives up after six of the error flag
     * and eight of the delimiter. */
    wait_time(c, WAIT_CAN1 + n, c->now + 26 * (nh_time)m.bit_ps);
}

/* The put index of a queue goes on to a buffer that is free, if there is one. */
static void can_put_free(fdcan *f) {
    for (uint32_t k = 0; k < CAN_DEEP && (f->pending >> f->tx_put & 1); k++)
        f->tx_put = (uint8_t)((f->tx_put + 1) % CAN_DEEP);
}

/* A buffer is free again. The FIFO goes on to the next one that waits. */
static void can_release(fdcan *f, uint32_t i) {
    f->pending &= (uint8_t)~BIT(i);
    f->cancels &= (uint8_t)~BIT(i);
    if (f->txbc & BIT(24)) {
        can_put_free(f);
        return;
    }
    while (f->tx_get != f->tx_put && !(f->pending >> f->tx_get & 1))
        f->tx_get = (uint8_t)((f->tx_get + 1) % CAN_DEEP);
    if (!f->pending) {
        f->tx_get = f->tx_put;
        f->ir |= IR_TFE;
    } else if (!(f->pending >> f->tx_get & 1)) { /* it was full, so both indices are equal */
        do
            f->tx_get = (uint8_t)((f->tx_get + 1) % CAN_DEEP);
        while (!(f->pending >> f->tx_get & 1));
    }
}

static void can_cancelled(fdcan *f, uint32_t i) {
    f->txbcf |= (uint8_t)BIT(i);
    if (f->txbcie >> i & 1)
        f->ir |= IR_TCF;
}

static void can_event(fdcan *f, const nh_msg *m, uint32_t i, bool cancelled) {
    const uint32_t *e = &f->ram[RAM_TX + i * CAN_ELEMENT];
    if (!(e[1] & CAN_EFC))
        return;
    can_fifo *q = &f->events;
    if (q->fill == CAN_DEEP) {
        f->ir |= IR_TEFL;
        return;
    }
    uint32_t *to = &f->ram[RAM_EVENTS + 2 * q->put];
    to[0] = e[0] & 0x7fffffff;
    to[1] = (e[1] & 0xff0f0000u) | (cancelled ? 2u : 1u) << 22 | (m->flags & NH_FD ? CAN_FDF : 0) |
            (m->fast_ps ? CAN_BRS : 0);
    q->put = (uint8_t)((q->put + 1) % CAN_DEEP);
    q->fill++;
    f->ir |= q->fill == CAN_DEEP ? IR_TEFN | IR_TEFF : IR_TEFN;
}

static void can_sent(nh_part *p, chip *c, int n, const nh_msg *m, bool good) {
    fdcan *f = &c->comms.can[n];
    if (!f->on_wire)
        return;
    uint32_t i = f->on_wire - 1u;
    bool broken = !m || (m->flags & NH_BAD), dismissed = (f->cccr & CAN_DAR) || (f->cancels >> i & 1);
    f->on_wire = 0;
    if (good || (can_loops(f) && !broken)) {
        can_well(f, true, m->fast_ps);
        can_event(f, m, i, dismissed);
        f->txbto |= (uint8_t)BIT(i);
        if (f->txbtie >> i & 1)
            f->ir |= IR_TC;
        if (f->cancels >> i & 1)
            can_cancelled(f, i);
        can_release(f, i);
        if (can_loops(f))
            can_accept(f, m);
        if (f->cccr & CAN_TXP) { /* RM 44.3.4: two bits of a quiet bus after the three that part all frames */
            f->pauses = true;
            wait_time(c, WAIT_CAN1 + n, c->now + 5 * (nh_time)can_slow(c, n));
        }
    } else {
        /* What it sends does not come back: it reads recessive in its first bit. Else others have
         * raised an error flag. */
        bool returns = m && pad_connected(c, B_FDCAN1 + n, SIG_RX) && pad_connected(c, B_FDCAN1 + n, SIG_TX);
        can_error(f, !broken ? LEC_ACK : returns ? LEC_BIT1 : LEC_BIT0, true);
        if (dismissed) {
            can_cancelled(f, i);
            can_release(f, i);
        }
        if (f->off) {
            can_leave(p, c, n);
            if (!f->noted)
                nh_note(p, "the CAN controller has left the bus after more than 255 errors while sending: is its "
                           "transceiver on, and "
                           "do all nodes use one bit rate?");
            f->noted = true;
        }
    }
    can_wire(p, c, n);
    can_send(p, c, n);
    can_tell(p, c, n);
}

/* ------------------------------------------------------------------ the bus */

/* What it sends breaks off, and it hears nothing any more. */
static void can_leave(nh_part *p, chip *c, int n) {
    fdcan *f = &c->comms.can[n];
    if (f->on_wire)
        talk_cut(p, c, TALK_CAN + n);
    f->on_wire = 0;
    f->joined = f->pauses = false;
    wait_time(c, WAIT_CAN1 + n, NH_NEVER);
}

static bool can_runs(const chip *c, int n) {
    return !(c->comms.can[n].cccr & CAN_INIT) && block_on(c, B_FDCAN1 + n) && can_quantum(c, n);
}

/* What the runtime has to know: pins, rates, whether it takes part */
static void can_wire(nh_part *p, chip *c, int n) {
    fdcan *f = &c->comms.can[n];
    int tx = pin_with(c, B_FDCAN1 + n, SIG_TX), rx = pin_with(c, B_FDCAN1 + n, SIG_RX);
    bool pins = tx != NH_NOWHERE && rx != NH_NOWHERE;
    if (talk_attach(p, c, TALK_CAN + n, pins ? NH_CAN : NH_NO_PORT, tx, rx, NH_NOWHERE)) {
        f->told = 0;
        if (f->on_wire)
            wait_time(c, WAIT_CAN1 + n, c->now + 26 * (nh_time)can_slow(c, n));
    }
    if (!pins)
        return;
    bool hears = f->joined && !can_loops(f);
    uint8_t now = (uint8_t)(1 | hears << 1 | !!(f->cccr & CAN_MON) << 2 | can_passive(f) << 3);
    if (now == f->told)
        return;
    f->told = now;
    nh_msg as = {.bit_ps = can_slow(c, n)};
    if (f->cccr & CAN_FDOE) {
        as.fast_ps = can_fast(c, n);
        as.flags = NH_FD;
    }
    as.flags |= (uint8_t)((f->cccr & CAN_MON ? NH_SILENT : 0) | (can_passive(f) ? NH_PASSIVE : 0));
    nh_listen(p, NH_CHIP_PORT + TALK_CAN + n, hears ? &as : NULL);
}

/* INIT = 0: it waits for a quiet bus. That the bus is quiet is taken for granted. */
static void can_join(nh_part *p, chip *c, int n) {
    fdcan *f = &c->comms.can[n];
    if (!can_runs(c, n))
        return;
    uint32_t slow = can_slow(c, n), fast = can_fast(c, n), top = bus_cycles(c, B_FDCAN1 + n);
    if (can_quantum(c, n) + 1 < c->rcc.hclk * top)
        nh_fault(p, "the time quantum clock of %s is faster than PCLK1 (RM 44.3.3)", can_name[n]);
    if ((f->nbtp >> 8 & 0xff) + (f->nbtp & 0x7f) + 3 < 4)
        nh_fault(p, "a bit of %s has fewer than 4 time quanta (RM 44.4.7)", can_name[n]);
    if ((f->cccr & CAN_FDOE) && (f->cccr & CAN_BRSE) && fast > slow)
        nh_fault(p, "the data phase of %s is slower than the arbitration (RM 44.4.3)", can_name[n]);
    f->told = 0;
    f->since = c->now;
    wait_time(c, WAIT_CAN1 + n, c->now + (f->off ? CAN_RECOVERY : 1) * CAN_IDLE_BITS * (nh_time)slow);
    can_wire(p, c, n);
}

static void can_due(nh_part *p, chip *c, int n) {
    fdcan *f = &c->comms.can[n];
    if (f->pauses) {
        f->pauses = false;
        can_send(p, c, n);
        return;
    }
    if (f->joined) {
        can_sent(p, c, n, NULL, false);
        return;
    }
    f->joined = true;
    if (f->off) { /* RM 44.4.13: the counters begin anew. */
        uint32_t before = can_state(f);
        f->off = false;
        f->tec = f->rec = 0;
        can_counted(f, before);
    }
    can_wire(p, c, n);
    can_send(p, c, n);
    can_tell(p, c, n);
}

static nh_out can_out(chip *c, int n, int signal) {
    uint32_t forced = c->comms.can[n].test >> 5 & 3;
    return signal != SIG_TX ? NH_Z : forced == 2 ? NH_LOW : NH_HIGH;
}

static void can_in(nh_part *p, chip *c, int n, int signal, bool high) {
    (void)signal;
    (void)high;
    can_wire(p, c, n);
}

static void can_clock(nh_part *p, chip *c, int n) {
    fdcan *f = &c->comms.can[n];
    uint64_t quantum = block_on(c, B_FDCAN1 + n) ? can_quantum(c, n) : 0;
    if (quantum == f->quantum)
        return;
    f->quantum = quantum;
    if (f->cccr & CAN_INIT)
        return;
    nh_fault(p, "the clock of %s changes while it takes part in the bus", can_name[n]);
    can_leave(p, c, n);
    can_join(p, c, n);
}

/* --------------------------------------------------------------- registers */

static void can_reset(nh_part *p, chip *c, int n) {
    fdcan *f = &c->comms.can[n];
    can_leave(p, c, n);
    uint8_t calls = f->calls;
    *f = (fdcan){.calls = calls, .cccr = CAN_INIT, .nbtp = 0x06000a03, .dbtp = 0xa33, .xidam = 0x1fffffff};
    f->lec = f->dlec = LEC_SAME;
    f->quantum = block_on(c, B_FDCAN1 + n) ? can_quantum(c, n) : 0;
    /* No reset clears the message RAM, and after power-up it holds anything: filters that nobody has
     * written let in what they like. */
    for (uint32_t i = 0; i < CAN_RAM_WORDS; i++)
        f->ram[i] = 0x9e3779b9u * (i + 1);
    can_wire(p, c, n);
    can_tell(p, c, n);
    pad_out(p, c, B_FDCAN1 + n, SIG_TX);
}

/* RM 44.3.4: what CCE = 1 resets */
static void can_clear(fdcan *f) {
    memset(f->rx, 0, sizeof f->rx);
    f->events = (can_fifo){0};
    f->hpms = 0;
    f->pending = f->cancels = f->txbto = f->txbcf = f->tx_put = f->tx_get = 0;
}

static uint32_t can_fifo_status(const fdcan *f, const can_fifo *q, uint32_t lost) {
    return q->fill | (uint32_t)q->get << 8 | (uint32_t)q->put << 16 | (q->fill == CAN_DEEP ? BIT(24) : 0) |
           (f->ir & lost ? BIT(25) : 0);
}

static uint32_t can_queue_status(const fdcan *f) {
    bool queue = f->txbc & BIT(24), full = f->pending == BIT(CAN_DEEP) - 1;
    uint32_t free = 0;
    /* A FIFO in which something was cancelled has holes; only what follows the put index is free. */
    for (uint32_t i = f->tx_put; !full && free < CAN_DEEP && !(f->pending >> i & 1); i = (i + 1) % CAN_DEEP)
        free++;
    return (queue ? 0 : free | (uint32_t)f->tx_get << 8) | (uint32_t)f->tx_put << 16 | (full ? BIT(21) : 0);
}

static uint32_t can_psr(chip *c, int n) {
    fdcan *f = &c->comms.can[n];
    uint32_t v =
        f->lec | can_state(f) | (uint32_t)f->dlec << 8 | (f->got_fast ? BIT(12) : 0) | (f->got_fd ? BIT(13) : 0);
    v |= (f->on_wire ? 3u : f->joined ? 1u : 0u) << 3;
    if ((f->dbtp & BIT(23)) && f->joined)
        v |= (f->tdcr >> 8 & 0x7f) << 16;
    if (f->off && !(f->cccr & CAN_INIT)) /* RM: each eleven bits that pass */
        v = (v & ~7u) | (c->now - f->since >= CAN_IDLE_BITS * (nh_time)can_slow(c, n) ? LEC_BIT0 : f->lec);
    f->lec = f->dlec = LEC_SAME;
    f->got_fast = f->got_fd = false;
    return v;
}

static uint32_t can_ecr(chip *c, int n) {
    fdcan *f = &c->comms.can[n];
    uint32_t rec = f->rec, tec = f->tec > 255 ? 255 : f->tec, cel = f->cel;
    if (f->off && !(f->cccr & CAN_INIT)) {
        nh_time runs = (c->now - f->since) / (CAN_IDLE_BITS * (nh_time)can_slow(c, n));
        rec = runs > 127 ? 127 : (uint32_t)runs;
    }
    f->cel = 0;
    return tec | (rec > 127 ? 127 : rec) << 8 | (rec > 127 ? BIT(15) : 0) | cel << 16;
}

static uint32_t can_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    fdcan *f = &c->comms.can[n];
    uint32_t v = 0;
    if (bytes != 4)
        refuse(p, "reading a register of FDCAN in parts");
    switch (reg & ~3u) {
    case CAN_PSR:
        return can_psr(c, n);
    case CAN_ECR:
        return can_ecr(c, n);
    case CAN_CREL:
        v = 0x32141218;
        break;
    case CAN_ENDN:
        v = 0x87654321;
        break;
    case CAN_DBTP:
        v = f->dbtp;
        break;
    case CAN_TEST:
        return f->test | (pad_seen(c, B_FDCAN1 + n, SIG_RX) ? BIT(7) : 0);
    case CAN_RWD:
        v = f->rwd;
        break;
    case CAN_CCCR:
        v = f->cccr;
        break;
    case CAN_NBTP:
        v = f->nbtp;
        break;
    case CAN_TSCC:
    case CAN_TSCV:
        break;
    case CAN_TOCC:
        v = 0xffff0000;
        break;
    case CAN_TOCV:
        v = 0xffff;
        break;
    case CAN_TDCR:
        v = f->tdcr;
        break;
    case CAN_IR:
        v = f->ir;
        break;
    case CAN_IE:
        v = f->ie;
        break;
    case CAN_ILS:
        v = f->ils;
        break;
    case CAN_ILE:
        v = f->ile;
        break;
    case CAN_RXGFC:
        v = f->rxgfc;
        break;
    case CAN_XIDAM:
        v = f->xidam;
        break;
    case CAN_HPMS:
        v = f->hpms;
        break;
    case CAN_RXF0S:
        v = can_fifo_status(f, &f->rx[0], BIT(2));
        break;
    case CAN_RXF1S:
        v = can_fifo_status(f, &f->rx[1], BIT(5));
        break;
    case CAN_RXF0A:
        v = f->rx[0].acked;
        break;
    case CAN_RXF1A:
        v = f->rx[1].acked;
        break;
    case CAN_TXBC:
        v = f->txbc;
        break;
    case CAN_TXFQS:
        v = can_queue_status(f);
        break;
    case CAN_TXBRP:
        v = f->pending;
        break;
    case CAN_TXBAR:
        break;
    case CAN_TXBCR:
        v = f->cancels;
        break;
    case CAN_TXBTO:
        v = f->txbto;
        break;
    case CAN_TXBCF:
        v = f->txbcf;
        break;
    case CAN_TXBTIE:
        v = f->txbtie;
        break;
    case CAN_TXBCIE:
        v = f->txbcie;
        break;
    case CAN_TXEFS:
        v = can_fifo_status(f, &f->events, IR_TEFL);
        break;
    case CAN_TXEFA:
        v = f->events.acked;
        break;
    case CAN_CKDIV:
        if (!n) {
            v = f->ckdiv;
            break;
        }
        /* fall through */
    default:
        no_register(p, can_name[n], reg);
        return 0;
    }
    stays(p, c, NEVER);
    return v;
}

static void can_write_cccr(nh_part *p, chip *c, int n, uint32_t value) {
    static const char *const only = "can only be set in FDCAN_CCCR while INIT = CCE = 1 (RM 44.3.4)";
    fdcan *f = &c->comms.can[n];
    uint32_t old = f->cccr;
    if (value & CAN_CCCR_REFUSED)
        refuse(p, "restricted operation, clock stop or the format before ISO (FDCAN_CCCR)");
    value &= CAN_CCCR_BITS & ~CAN_CCCR_REFUSED;
    if (!can_changeable(f)) {
        uint32_t set = value & ~old, changed = value ^ old;
        if ((set & (CAN_MON | CAN_TESTS)) ||
            (changed & (CAN_DAR | CAN_FDOE | CAN_BRSE | BIT(12) | BIT(13) | CAN_TXP))) {
            nh_fault(p, "MON, TEST, DAR, FDOE, BRSE, PXHD, EFBI and TXP %s", only);
            value = (value & (CAN_INIT | CAN_CCE)) | (old & ~(CAN_INIT | CAN_CCE));
        }
    }
    if ((value & ~old & CAN_CCE) && !(old & CAN_INIT)) {
        nh_fault(p, "CCE can only be set while INIT = 1 (RM 44.3.4)");
        value &= ~CAN_CCE;
    }
    if (!(value & CAN_INIT))
        value &= ~CAN_CCE;
    f->cccr = value;
    if (!(value & CAN_TESTS))
        f->test = 0;
    if (value & ~old & CAN_CCE)
        can_clear(f);
    if (value & CAN_MON)
        f->pending = f->cancels = 0;
    if (value & ~old & CAN_INIT)
        can_leave(p, c, n);
    else if (old & ~value & CAN_INIT)
        can_join(p, c, n);
}

static void can_add(nh_part *p, fdcan *f, uint32_t bits) {
    if (f->cccr & CAN_CCE) {
        nh_fault(p, "FDCAN_TXBAR is written while CCE = 1 (RM 44.3.4)");
        return;
    }
    if (f->cccr & CAN_MON)
        return;
    bits &= ~(uint32_t)f->pending;
    bool queue = f->txbc & BIT(24);
    for (uint32_t k = 0; k < CAN_DEEP && bits; k++) {
        uint32_t i = queue ? k : f->tx_put;
        if (!(bits >> i & 1)) {
            if (queue)
                continue;
            nh_fault(p, "FDCAN_TXBAR asks for another buffer of the FIFO than that of the put index %u", (unsigned)i);
            return;
        }
        bits &= ~BIT(i);
        f->pending |= (uint8_t)BIT(i);
        f->txbto &= (uint8_t)~BIT(i);
        f->txbcf &= (uint8_t)~BIT(i);
        if (!queue)
            f->tx_put = (uint8_t)((i + 1) % CAN_DEEP);
    }
    if (queue)
        can_put_free(f);
}

static void can_cancel(nh_part *p, fdcan *f, uint32_t bits) {
    if (f->cccr & CAN_CCE) {
        nh_fault(p, "FDCAN_TXBCR is written while CCE = 1 (RM 44.3.4)");
        return;
    }
    for (uint32_t i = 0; i < CAN_DEEP; i++) {
        if (!(bits >> i & 1))
            continue;
        if (f->on_wire == i + 1) {
            f->cancels |= (uint8_t)BIT(i);
            continue;
        }
        bool waited = f->pending >> i & 1;
        can_cancelled(f, i);
        if (waited)
            can_release(f, i);
    }
}

static void can_take(nh_part *p, can_fifo *q, const char *name, uint32_t index) {
    uint32_t gone = (index + CAN_DEEP - q->get) % CAN_DEEP + 1;
    if (index >= CAN_DEEP || gone > q->fill) {
        nh_fault(p, "%s acknowledges element %u, which holds nothing (RM 44.3.7)", name, (unsigned)index);
        return;
    }
    q->acked = (uint8_t)index;
    q->get = (uint8_t)((index + 1) % CAN_DEEP);
    q->fill -= (uint8_t)gone;
}

static void can_write_free(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value) {
    fdcan *f = &c->comms.can[n];
    switch (reg) {
    case CAN_CCCR:
        can_write_cccr(p, c, n, value);
        break;
    case CAN_TEST:
        if (!(f->cccr & CAN_TESTS)) {
            if ((value & 0x70) != f->test)
                nh_fault(p, "FDCAN_TEST can only be written while TEST = 1 (RM 44.4.4)");
            break;
        }
        if ((value >> 5 & 3) == 1 || ((value & CAN_LBCK) && (f->cccr & CAN_MON)))
            refuse(p, "internal loop-back or the sample point at the pin (FDCAN_TEST)");
        else
            f->test = value & 0x70;
        break;
    case CAN_IR:
        f->ir &= ~value;
        break;
    case CAN_IE:
        f->ie = value & 0xffffff;
        break;
    case CAN_ILS:
        f->ils = value & 0x7f;
        break;
    case CAN_ILE:
        f->ile = value & 3;
        break;
    case CAN_RXF0A:
        can_take(p, &f->rx[0], "FDCAN_RXF0A", value & 7);
        break;
    case CAN_RXF1A:
        can_take(p, &f->rx[1], "FDCAN_RXF1A", value & 7);
        break;
    case CAN_TXEFA:
        can_take(p, &f->events, "FDCAN_TXEFA", value & 3);
        break;
    case CAN_TXBAR:
        can_add(p, f, value & 7);
        break;
    case CAN_TXBCR:
        can_cancel(p, f, value & 7);
        break;
    case CAN_TXBTIE:
        f->txbtie = value & 7;
        break;
    case CAN_TXBCIE:
        f->txbcie = value & 7;
        break;
    case CAN_TSCV: /* clears a counter that stands at 0, and presets one that is full */
    case CAN_TOCV:
    case CAN_CREL:
    case CAN_ENDN:
    case CAN_ECR:
    case CAN_PSR:
    case CAN_HPMS:
    case CAN_RXF0S:
    case CAN_RXF1S:
    case CAN_TXFQS:
    case CAN_TXBRP:
    case CAN_TXBTO:
    case CAN_TXBCF:
    case CAN_TXEFS:
        break;
    default:
        no_register(p, can_name[n], reg);
    }
}

/* Where a register of the configuration is kept, or NULL */
static uint32_t *can_config(fdcan *f, uint32_t reg, uint32_t *bits) {
    switch (reg) {
    case CAN_DBTP:
        *bits = 0x9f1fff;
        return &f->dbtp;
    case CAN_NBTP:
        *bits = 0xffffff7f;
        return &f->nbtp;
    case CAN_RWD:
        *bits = 0xff;
        return &f->rwd;
    case CAN_TDCR:
        *bits = 0x7f7f;
        return &f->tdcr;
    case CAN_RXGFC:
        *bits = 0x0f1f033f;
        return &f->rxgfc;
    case CAN_XIDAM:
        *bits = 0x1fffffff;
        return &f->xidam;
    case CAN_TXBC:
        *bits = BIT(24);
        return &f->txbc;
    case CAN_CKDIV:
        *bits = 15;
        return &f->ckdiv;
    }
    return NULL;
}

static void can_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    fdcan *f = &c->comms.can[n];
    uint32_t bits = 0, *config = can_config(f, reg, &bits);
    bool counters = reg == CAN_TSCC || reg == CAN_TOCC;
    if (bytes != 4) {
        refuse(p, "writing a register of FDCAN in parts");
        return;
    }
    if (n && reg == CAN_CKDIV) {
        nh_fault(p, "%s has no FDCAN_CKDIV: that of FDCAN1 divides for all (RM 44.4.37)", can_name[n]);
        return;
    }
    if ((config || counters) && !can_changeable(f)) {
        nh_fault(p, "the register 0x%02x of %s can only be written while INIT = CCE = 1 (RM 44.3.4)", (unsigned)reg,
                 can_name[n]);
        return;
    }
    if (config)
        *config = value & bits;
    else if (!counters)
        can_write_free(p, c, n, reg, value);
    else if (reg == CAN_TSCC ? value & 3 : value & 1)
        refuse(p, "the time stamp or timeout counter of FDCAN (FDCAN_TSCC, FDCAN_TOCC)");
    f->quantum = can_quantum(c, n);
    for (int other = 1; reg == CAN_CKDIV && other < CANS; other++)
        can_clock(p, c, other);
    can_wire(p, c, n);
    can_send(p, c, n);
    can_tell(p, c, n);
    pad_out(p, c, B_FDCAN1 + n, SIG_TX);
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

/* ------------------------------------------------------------- message RAM */

/* All of them share one memory, an instance behind the other: RM 44.3.6. Table 3 looks as if each had a
 * KiB of its own. */
static uint32_t canram_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t at = reg / 4 % CAN_RAM_WORDS, k = reg / 4 / CAN_RAM_WORDS;
    if (k >= CANS) {
        no_register(p, "the message RAM", reg);
        return 0;
    }
    return c->comms.can[k].ram[at] >> 8 * (reg & 3) & lanes(bytes);
}

static void canram_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t at = reg / 4 % CAN_RAM_WORDS, k = reg / 4 / CAN_RAM_WORDS;
    if (k >= CANS) {
        no_register(p, "the message RAM", reg);
        return;
    }
    fdcan *f = &c->comms.can[k];
    if (bytes != 4) {
        refuse(p, "writing the message RAM of FDCAN other than by words (RM 44.3.6)");
        return;
    }
    if (at >= RAM_TX && (f->pending >> (at - RAM_TX) / CAN_ELEMENT & 1))
        nh_fault(p, "transmit buffer %u of %s is written while it waits to be sent",
                 (unsigned)(at - RAM_TX) / CAN_ELEMENT, can_name[k]);
    f->ram[at] = value;
}

static const block_kind canram_kind = {.read = canram_read, .write = canram_write};
