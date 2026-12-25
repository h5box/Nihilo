/* twai.c - the controller for classic CAN (TRM chapter 31).
 *
 * Frames are messages: the runtime settles who goes first and what a frame meets. So nobody here knows
 * when arbitration was lost or where in a frame an error was: the interrupt of the one is never raised,
 * and the registers that would tell the place are not modelled. Nor are the modes to listen only and to test
 * itself, two filters, error counters set by the program, and requests that are taken back or made once only. */

/* Offsets / 4 */
enum {
    TW_MODE,
    TW_CMD,
    TW_STATUS,
    TW_INT,
    TW_ENA,
    TW_TIMING_0 = 0x18 / 4,
    TW_TIMING_1,
    TW_LIMIT = 0x34 / 4,
    TW_REC,
    TW_TEC,
    TW_DATA, /* 13 of them */
    TW_COUNT = 0x74 / 4,
    TW_CLOCK = 0x7c / 4,
};
/* TWAI_MODE_REG */
#define TW_RESET BIT(0)
#define TW_ONE_FILTER BIT(3)
/* TWAI_CMD_REG */
#define TW_TX_REQ BIT(0)
#define TW_RELEASE BIT(2)
#define TW_CLR_OVERRUN BIT(3)
/* TWAI_INT_RAW_REG */
#define TW_RXI BIT(0)
#define TW_TXI BIT(1)
#define TW_EWI BIT(2)
#define TW_DOI BIT(3)
#define TW_EPI BIT(5)
#define TW_BEI BIT(7)
/* Frame information, TRM table 31.4-4 */
#define TW_FF 0x80
#define TW_RTR 0x40

static const reg twai_regs[] = {
    {TW_MODE, 1, PLAIN, TW_RESET, TW_RESET | TW_ONE_FILTER, "TWAI_MODE_REG"},
    {TW_CMD, 1, ACTS, 0, TW_TX_REQ | TW_RELEASE | TW_CLR_OVERRUN, "TWAI_CMD_REG"},
    {TW_STATUS, 1, SHOWN, 0, 0, "TWAI_STATUS_REG"},
    {TW_INT, 1, SHOWN, 0, 0, "TWAI_INT_RAW_REG"},
    {TW_ENA, 1, PLAIN, 0, 0xef, "TWAI_INT_ENA_REG"},
    {TW_TIMING_0, 1, PLAIN, 0, 0xdfff, "TWAI_BUS_TIMING_0_REG"},
    {TW_TIMING_1, 1, PLAIN, 0, 0xff, "TWAI_BUS_TIMING_1_REG"},
    {TW_LIMIT, 1, PLAIN, 96, 0xff, "TWAI_ERR_WARNING_LIMIT_REG"},
    {TW_REC, 1, SHOWN, 0, 0, "TWAI_RX_ERR_CNT_REG"},
    {TW_TEC, 1, SHOWN, 0, 0, "TWAI_TX_ERR_CNT_REG"},
    {TW_DATA, FRAME_BYTES, SHOWN, 0, 0xff, "TWAI_DATA_n_REG"},
    {TW_COUNT, 1, SHOWN, 0, 0, "TWAI_RX_MESSAGE_CNT_REG"},
    {TW_CLOCK, 1, PLAIN, 0, 0x1ff, "TWAI_CLOCK_DIVIDER_REG"},
};

/* ------------------------------------------------------------- interrupts */

static bool twai_warns(const twai *t) {
    return t->tec >= t->r[TW_LIMIT] || t->rec >= t->r[TW_LIMIT];
}

static bool twai_passive(const twai *t) {
    return t->tec > 127 || t->rec > 127;
}

/* TRM 31.4.3: one that is not enabled leaves no trace. That of the receiver lasts as long as there are
 * messages. */
static void twai_raise(chip *c, uint32_t what) {
    twai *t = &c->twai;
    t->raw = (t->raw | (what & t->r[TW_ENA])) & ~TW_RXI;
    if (t->count)
        t->raw |= TW_RXI & t->r[TW_ENA];
    source(c, SOURCE_TWAI, t->raw);
}

/* ---------------------------------------------------------------- the bus */

/* TRM 31.4.2 */
static uint32_t twai_bit(const chip *c) {
    uint32_t t0 = c->twai.r[TW_TIMING_0], t1 = c->twai.r[TW_TIMING_1];
    uint32_t quanta = 1 + (t1 & 15) + 1 + (t1 >> 4 & 7) + 1;
    return (uint32_t)(2 * apb_period(c) * ((t0 & 0x1fff) + 1) * quanta);
}

static void twai_listen(nh_part *p, const chip *c) {
    const twai *t = &c->twai;
    nh_msg as = {.bit_ps = t->bit_ps};
    as.flags = twai_passive(t) ? NH_PASSIVE : 0;
    nh_listen(p, CAN_PORT, t->joined ? &as : NULL);
}

static void twai_send(nh_part *p, const chip *c) {
    const twai *t = &c->twai;
    const uint8_t *b = t->tx;
    nh_msg m = {.bit_ps = t->bit_ps, .length = b[0] & 15};
    const uint8_t *data = b + 3;
    m.id = (uint32_t)b[1] << 3 | b[2] >> 5;
    if (b[0] & TW_FF) {
        m.flags |= NH_EXTENDED;
        m.id = (uint32_t)b[1] << 21 | (uint32_t)b[2] << 13 | (uint32_t)b[3] << 5 | b[4] >> 3;
        data = b + 5;
    }
    if (b[0] & TW_RTR)
        m.flags |= NH_REMOTE;
    for (int i = 0; i < m.length && !(b[0] & TW_RTR); i++)
        m.data[i] = data[i];
    nh_send(p, CAN_PORT, &m);
}

/* TRM 31.4.1.1: off the bus at once, with what was being sent. */
static void twai_leave(nh_part *p, chip *c) {
    static const int none[4] = {NH_NOWHERE, NH_NOWHERE, NH_NOWHERE, NH_NOWHERE};
    twai *t = &c->twai;
    if (t->attached)
        nh_attach(p, CAN_PORT, NH_NO_PORT, none);
    t->attached = t->joined = t->pending = false;
    wait_for(c, WAIT_TWAI, NEVER);
}

static void twai_enter(nh_part *p, chip *c) {
    twai *t = &c->twai;
    int pins[4] = {pin_sends(c, SIGNAL_TWAI), pin_hears(p, c, SIGNAL_TWAI), NH_NOWHERE, NH_NOWHERE};
    if (pins[0] == NH_NOWHERE || pins[1] == NH_NOWHERE)
        nh_fault(p, "the CAN controller goes to the bus without a pin for %s", pins[0] < 0 ? "TX" : "RX");
    if (!(t->r[TW_MODE] & TW_ONE_FILTER))
        refuse(p, "the mode of the CAN controller with two filters");
    t->bit_ps = twai_bit(c);
    t->attached = true;
    nh_attach(p, CAN_PORT, NH_CAN, pins);
    twai_listen(p, c);
    /* 11 recessive bits, and 128 times that after too many errors (TRM 31.4.7.3). What others say
     * meanwhile, which would make it longer, is left out. */
    t->since = c->now;
    wait_for(c, WAIT_TWAI, c->now + (t->off ? 128 : 1) * 11 * (nh_time)t->bit_ps);
}

/* Calls for what follows from other counters. `warned`, `passive`: as it was before */
static void twai_counted(nh_part *p, chip *c, bool warned, bool passive) {
    twai *t = &c->twai;
    uint32_t what = 0;
    if (t->tec > 255) { /* TRM 31.4.7.3 */
        t->tec = 127;
        t->rec = 0;
        t->off = true;
        t->r[TW_MODE] |= TW_RESET;
        twai_leave(p, c);
        twai_raise(c, TW_EWI);
        if (!t->noted)
            nh_note(p, "the CAN controller has left the bus after more than 255 errors while sending: is its "
                       "transceiver on, and "
                       "do all nodes use one bit rate?");
        t->noted = true;
        return;
    }
    if (twai_warns(t) != warned)
        what |= TW_EWI;
    if (twai_passive(t) != passive) {
        what |= TW_EPI;
        twai_listen(p, c);
    }
    twai_raise(c, what);
}

static void twai_due(nh_part *p, chip *c) {
    twai *t = &c->twai;
    if (t->off) {
        t->off = false;
        t->tec = 0;
        twai_raise(c, TW_EWI);
    }
    t->joined = true;
    twai_listen(p, c);
    if (t->pending)
        twai_send(p, c);
}

static void twai_sent(nh_part *p, chip *c, const nh_msg *m, bool good) {
    twai *t = &c->twai;
    bool warned = twai_warns(t), passive = twai_passive(t);
    if (good) {
        t->pending = false;
        t->complete = true;
        t->tec -= t->tec > 0;
        twai_raise(c, TW_TXI);
    } else {
        /* TRM 31.2.3.3: a passive one alone on the bus stays there. */
        if (m->flags & NH_BAD || !passive)
            t->tec += 8;
        twai_raise(c, TW_BEI);
    }
    twai_counted(p, c, warned, passive);
    if (t->pending)
        twai_send(p, c);
}

/* -------------------------------------------------------------- receiving */

/* TRM figure 31.4-2 */
static bool twai_accepts(const twai *t, const uint8_t *b, uint32_t length) {
    uint32_t seen, counts;
    if (b[0] & TW_FF) {
        seen = (uint32_t)b[1] << 24 | (uint32_t)b[2] << 16 | (uint32_t)b[3] << 8 | b[4];
        counts = 0xfffffffc;
    } else {
        seen = (uint32_t)b[1] << 24 | (uint32_t)b[2] << 16;
        counts = 0xfff00000;
        for (uint32_t i = 3; i < 5 && i < length; i++) {
            seen |= (uint32_t)b[i] << 8 * (4 - i);
            counts |= 0xffu << 8 * (4 - i);
        }
    }
    uint32_t code = 0, any = 0;
    for (int i = 0; i < 4; i++) {
        code = code << 8 | t->filter[i];
        any = any << 8 | t->filter[4 + i];
    }
    return !((seen ^ code) & ~any & counts);
}

static void twai_store(nh_part *p, chip *c, const uint8_t *b, uint32_t length) {
    twai *t = &c->twai;
    if (t->count == TWAI_FRAMES) {
        nh_note(p, "more than %d frames wait in the CAN controller, which counts no further", TWAI_FRAMES);
        return;
    }
    twai_frame *f = &t->rx[(t->first + t->count++) % TWAI_FRAMES];
    f->length = (uint8_t)length;
    memcpy(f->bytes, b, FRAME_BYTES);
    f->missed = t->used + length > TWAI_FIFO; /* TRM 31.4.5 */
    if (f->missed) {
        f->length = (uint8_t)(TWAI_FIFO - t->used);
        nh_note(p, "a frame is lost: the FIFO of the CAN controller is full");
    }
    t->used += f->length;
    twai_raise(c, f->missed && !t->overrun ? TW_DOI : 0);
    t->overrun |= f->missed;
}

static void twai_heard(nh_part *p, chip *c, const nh_msg *m) {
    twai *t = &c->twai;
    bool warned = twai_warns(t), passive = twai_passive(t);
    if (!t->joined)
        return;
    if (m->flags & NH_BAD) {
        t->rec += t->rec < 128;
        twai_raise(c, TW_BEI);
        twai_counted(p, c, warned, passive);
        return;
    }
    t->rec = (uint8_t)(t->rec > 127 ? 127 : t->rec - (t->rec > 0));
    twai_counted(p, c, warned, passive);
    bool remote = m->flags & NH_REMOTE, extended = m->flags & NH_EXTENDED;
    uint8_t b[FRAME_BYTES] = {(uint8_t)((extended ? TW_FF : 0) | (remote ? TW_RTR : 0) | m->length)};
    uint32_t id = extended ? m->id << 3 | (remote ? 4 : 0) : m->id << 21 | (remote ? BIT(20) : 0);
    uint32_t n = 1;
    for (int i = 0; i < (extended ? 4 : 2); i++)
        b[n++] = (uint8_t)(id >> (24 - 8 * i));
    for (int i = 0; i < m->length && !remote; i++)
        b[n++] = m->data[i];
    if (twai_accepts(t, b, n))
        twai_store(p, c, b, n);
}

/* -------------------------------------------------------------- registers */

static uint32_t twai_reads(chip *c, uint32_t at) {
    twai *t = &c->twai;
    bool resting = t->r[TW_MODE] & TW_RESET;
    const twai_frame *f = &t->rx[t->first];
    uint32_t value;
    switch (at) {
    case TW_STATUS:
        /* RX_ST, TX_ST: a receiver is told of a frame at its end only. */
        return (t->count > 0) | (uint32_t)t->overrun << 1 | (uint32_t)!t->pending << 2 | (uint32_t)t->complete << 3 |
               (uint32_t)(t->pending && t->joined) << 5 | (uint32_t)twai_warns(t) << 6 | (uint32_t)t->off << 7 |
               (uint32_t)(t->count && f->missed) << 8;
    case TW_INT: /* TRM 31.4.3: reading clears all but that of the receiver. */
        value = t->raw;
        t->raw = 0;
        twai_raise(c, 0);
        return value;
    case TW_REC:
        return t->rec;
    case TW_TEC: /* while it waits to come back it counts the 128 times that it has to */
        if (t->off && !resting)
            return (uint32_t)(127 - (c->now - t->since) / (11 * (nh_time)t->bit_ps));
        return t->tec;
    case TW_COUNT:
        return t->count;
    default:
        at -= TW_DATA;
        if (resting)
            return at < 8 ? t->filter[at] : 0;
        return t->count ? f->bytes[at] : 0;
    }
}

static void twai_command(nh_part *p, chip *c, uint32_t value) {
    twai *t = &c->twai;
    if (t->r[TW_MODE] & TW_RESET) {
        nh_fault(p, "a command for the CAN controller in reset mode, where it has no effect (TRM 31.3.1)");
        return;
    }
    if (value & TW_RELEASE && t->count) {
        t->used -= t->rx[t->first].length;
        t->first = (uint8_t)((t->first + 1) % TWAI_FRAMES);
        t->count--;
    }
    if (value & TW_CLR_OVERRUN)
        t->overrun = false;
    twai_raise(c, 0);
    if (!(value & TW_TX_REQ))
        return;
    if (t->pending) {
        nh_fault(p, "the CAN controller is to send while it still does");
        return;
    }
    if ((t->tx[0] & 15) > 8) {
        nh_fault(p, "a CAN frame of %d bytes; there are 8 at most (TRM 31.4.4.2)", t->tx[0] & 15);
        return;
    }
    t->pending = true;
    t->complete = false;
    if (t->joined)
        twai_send(p, c);
}

static void twai_wrote(nh_part *p, chip *c, uint32_t at, uint32_t old, uint32_t value) {
    twai *t = &c->twai;
    bool resting = t->r[TW_MODE] & TW_RESET;
    if (at == TW_CMD) {
        twai_command(p, c, value);
    } else if (at == TW_MODE) {
        if (!(old & TW_RESET) && !(value & TW_RESET) && old != value)
            nh_fault(p, "the mode of the CAN controller is changed outside of reset mode (TRM 31.4.1)");
        if (value & ~old & TW_RESET)
            twai_leave(p, c);
        if (old & ~value & TW_RESET)
            twai_enter(p, c);
    } else if (at == TW_ENA) {
        t->raw &= value;
        twai_raise(c, 0);
    } else if (at - TW_DATA < FRAME_BYTES && !resting) {
        if (t->pending)
            nh_fault(p, "the transmit buffer of the CAN controller is written while it is being sent");
        t->tx[at - TW_DATA] = (uint8_t)value;
    } else if (!resting && at != TW_CLOCK) {
        nh_fault(p, "a setting of the CAN controller is written outside of reset mode (TRM 31.4.1.2)");
        if (at == TW_TIMING_0 || at == TW_TIMING_1 || at == TW_LIMIT)
            t->r[at] = old;
    } else if (at - TW_DATA < 8) {
        t->filter[at - TW_DATA] = (uint8_t)value;
    }
}

static void twai_reset(nh_part *p, chip *c) {
    twai *t = &c->twai;
    twai_leave(p, c);
    memset(t->filter, 0, sizeof t->filter);
    memset(t->tx, 0, sizeof t->tx);
    t->raw = 0;
    t->tec = 0;
    t->rec = t->first = t->count = 0;
    t->used = 0;
    t->off = t->overrun = t->complete = false;
    twai_raise(c, 0);
}
