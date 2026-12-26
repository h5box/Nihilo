/* rmt.c - channel 0 of the remote control peripheral as a sender of pulses (TRM chapter 33).
 *
 * The RAM is written directly and read in a ring. Left out and refused are channel 1, the receivers,
 * carriers, repetition, and access to the RAM through a FIFO. Nothing tells how far the sender is but the interrupt for
 * a number of words sent.
 *
 * When exactly the sender fetches a code the manual does not say. Because of the least length of a code
 * (TRM 33.3.2) it is taken to be fetched when the one before it begins. */

/* Offsets / 4 */
enum {
    RMT_CONF0 = 0x10 / 4,
    RMT_RAW = 0x38 / 4,
    RMT_ST,
    RMT_ENA,
    RMT_CLR,
    RMT_LIMIT = 0x58 / 4,
    RMT_SYS = 0x68 / 4,
    RMT_TOGETHER,
    RMT_DIVIDERS,
    RMT_RAM = 0x400 / 4,
};
/* RMT_CH0CONF0_REG */
#define RMT_TX_START BIT(0)
#define RMT_RD_RST BIT(1)
#define RMT_WRAP BIT(4)
#define RMT_IDLE_HIGH BIT(5)
#define RMT_IDLE_EN BIT(6)
#define RMT_CARRIER_EN BIT(21)
#define RMT_UPDATE BIT(24)
#define RMT_ONCE (RMT_TX_START | RMT_RD_RST | BIT(2) | RMT_UPDATE) /* read as 0 */
/* RMT_INT_RAW_REG */
#define RMT_TX_END BIT(0)
#define RMT_TX_THR BIT(8)
/* RMT_SYS_CONF_REG */
#define RMT_DIRECT BIT(0)
#define RMT_ACTIVE BIT(26)

static const reg rmt_regs[] = {
    {RMT_CONF0, 1, PLAIN, 0x710200, 0x177ff77, "RMT_CH0CONF0_REG"},
    {RMT_RAW, 1, PLAIN, 0, 0, "RMT_INT_RAW_REG"},
    {RMT_ST, 1, SHOWN, 0, 0, "RMT_INT_ST_REG"},
    {RMT_ENA, 1, PLAIN, 0, RMT_TX_END | RMT_TX_THR, "RMT_INT_ENA_REG"},
    {RMT_CLR, 1, ACTS, 0, ~0u, "RMT_INT_CLR_REG"},
    {RMT_LIMIT, 1, PLAIN, 0x80, BIT(20) | 0x1ff, "RMT_CH0_TX_LIM_REG"},
    {RMT_SYS, 1, PLAIN, 0x5000010, 0x87fffffb, "RMT_SYS_CONF_REG"},
    {RMT_TOGETHER, 1, PLAIN, 0, 0, "RMT_TX_SIM_REG"},
    {RMT_DIVIDERS, 1, ACTS, 0, 15, "RMT_REF_CNT_RST_REG"}, /* each start is taken to begin them anew */
    {RMT_RAM, 4 * RMT_BLOCK, PLAIN, 0, ~0u, "the RAM of the RMT"},
};

static output rmt_output(const chip *c) {
    return (output){true, true, c->rmt.high};
}

static void rmt_irqs(chip *c) {
    source(c, SOURCE_RMT, c->rmt.r[RMT_RAW] & c->rmt.r[RMT_ENA]);
}

static void rmt_level(nh_part *p, chip *c, bool high) {
    if (high == c->rmt.high)
        return;
    c->rmt.high = high;
    signal_changed(p, c, SIGNAL_RMT);
}

static void rmt_idle(nh_part *p, chip *c) {
    c->rmt.sending = false;
    wait_for(c, WAIT_RMT, NEVER);
    rmt_level(p, c, c->rmt.conf & RMT_IDLE_HIGH);
}

/* TRM figure 33.3-2: two codes in a word, the lower half first */
static void rmt_fetch(nh_part *p, chip *c) {
    rmt *t = &c->rmt;
    uint32_t codes = 2 * RMT_BLOCK * (t->conf >> 16 & 7);
    if (t->at == codes) {
        if (!(t->conf & RMT_WRAP))
            nh_fault(p, "the RMT has sent all its RAM and found no end (TRM 33.3.4.1)");
        t->at = 0;
    }
    t->next = (uint16_t)(t->r[RMT_RAM + t->at / 2] >> 16 * (t->at % 2));
    t->at++;
}

/* `since`: the end of the code before */
static void rmt_code(nh_part *p, chip *c, nh_time since) {
    rmt *t = &c->rmt;
    uint32_t code = t->next, divider = t->conf >> 8 & 0xff;
    if (!(code & 0x7fff)) {
        t->r[RMT_RAW] |= RMT_TX_END;
        rmt_irqs(c);
        rmt_idle(p, c);
        return;
    }
    nh_time length = (code & 0x7fff) * (nh_time)(divider ? divider : 256) * t->tick;
    if (length <= 5 * apb_period(c) + 6 * t->tick) /* formula 33.1 */
        nh_fault(p, "a pulse of %u ns from the RMT, which needs more than %u", (unsigned)(length / NH_NS),
                 (unsigned)((5 * apb_period(c) + 6 * t->tick) / NH_NS));
    t->until = since + length;
    wait_for(c, WAIT_RMT, t->until);
    rmt_fetch(p, c);
    rmt_level(p, c, code >> 15);
}

static void rmt_due(nh_part *p, chip *c) {
    /* TRM register 33.16: when so many words with two codes each have been sent */
    uint32_t limit = c->rmt.r[RMT_LIMIT] & 0x1ff;
    if (++c->rmt.sent >= 2 * limit && limit) {
        c->rmt.sent = 0;
        c->rmt.r[RMT_RAW] |= RMT_TX_THR;
        rmt_irqs(c);
    }
    rmt_code(p, c, c->rmt.until);
}

static void rmt_start(nh_part *p, chip *c) {
    rmt *t = &c->rmt;
    uint32_t sys = t->r[RMT_SYS], blocks = t->conf >> 16 & 7;
    if (!(sys & RMT_ACTIVE) || (sys >> 24 & 3) != 1 || sys >> 12 & 63)
        refuse(p, "the RMT with another clock than a whole part of APB_CLK");
    if (!(sys & RMT_DIRECT))
        refuse(p, "the RAM of the RMT through its FIFO (RMT_APB_FIFO_MASK = 0)");
    if (t->conf & RMT_CARRIER_EN || !(t->conf & RMT_IDLE_EN))
        refuse(p, "the RMT with a carrier, or without a level for its rest");
    if (t->conf != t->r[RMT_CONF0])
        nh_fault(p, "the RMT starts with settings that wait for RMT_CONF_UPDATE_CH0 (TRM 33.3.6)");
    if (!blocks || blocks > 4 || t->sending || t->at) {
        nh_fault(p, "the RMT starts %s",
                 t->sending ? "while it sends"
                 : t->at    ? "without RMT_MEM_RD_RST_CH0"
                            : "with no RAM");
        return;
    }
    t->tick = apb_period(c) * ((sys >> 4 & 0xff) + 1);
    t->sending = true;
    t->sent = 0;
    rmt_fetch(p, c);
    rmt_code(p, c, c->now);
}

static void rmt_wrote(nh_part *p, chip *c, uint32_t at, uint32_t value) {
    rmt *t = &c->rmt;
    if (at == RMT_CLR) {
        t->r[RMT_RAW] &= ~value;
        rmt_irqs(c);
    } else if (at == RMT_LIMIT) {
        t->r[at] &= ~BIT(20); /* a count of repetitions begins anew: there are none */
    } else if (at == RMT_ENA) {
        rmt_irqs(c);
    } else if (at == RMT_CONF0) {
        t->r[at] = value & ~RMT_ONCE;
        if (value & RMT_UPDATE) {
            t->conf = t->r[at];
            if (!t->sending)
                rmt_idle(p, c);
        }
        if (value & RMT_RD_RST && !t->sending)
            t->at = 0;
        if (value & RMT_TX_START)
            rmt_start(p, c);
    }
}

static void rmt_reset(nh_part *p, chip *c) {
    c->rmt.conf = 0;
    c->rmt.at = 0;
    rmt_irqs(c);
    rmt_idle(p, c);
}
