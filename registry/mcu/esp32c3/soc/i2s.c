/* i2s.c - I2S as the controller of two channels of 32 bits after Philips (TRM chapter 29), with GDMA behind it.
 * The receiver hears the clocks of the sender (I2S_SIG_LOOPBACK). All other formats, PDM, a receiver with a clock of
 * its own, the role of a target, MCLK and the interrupts of the unit are refused.
 *
 * A frame goes over the wire as one message of the runtime. The pins are those that the matrix has when it starts.
 * What the manual leaves open: a receiver that is switched on within a frame begins with the next one. */

/* Offsets / 4 */
enum {
    I2S_RX_CONF = 0x20 / 4,
    I2S_TX_CONF,
    I2S_RX_CONF1,
    I2S_TX_CONF1,
    I2S_RX_CLKM,
    I2S_TX_CLKM,
    I2S_RX_DIV,
    I2S_TX_DIV,
    I2S_RX_TDM = 0x50 / 4,
    I2S_TX_TDM,
    I2S_RXEOF = 0x64 / 4,
    I2S_STATE = 0x6c / 4,
};
/* RX_CONF and TX_CONF */
#define I2S_RESET BIT(0)
#define I2S_FIFO_RESET BIT(1)
#define I2S_START BIT(2)
#define I2S_SLAVE_MOD BIT(3)
#define I2S_UPDATE BIT(8)
#define I2S_PCM_BYPASS BIT(12)
#define I2S_STOP BIT(13) /* TX: STOP_EN; RX: the lower bit of STOP_MODE */
#define I2S_TDM_EN BIT(19)
#define I2S_SIG_LOOPBACK BIT(27)
#define I2S_ONCE (I2S_RESET | I2S_FIFO_RESET | I2S_UPDATE) /* read as 0 */
/* What decides about the format, and what it has to be. The manual says of HALF_SAMPLE_BITS that twice its value is a
 * period of WS, but it holds 15 after a reset, as does TDM_CHAN_BITS for 16 bits: it is taken to be one less, too. */
#define I2S_FORMAT 0x1f10e0u /* ... of the bits 5 to 7, 12 and 16 to 20 */
#define I2S_FORMAT_WANTED (I2S_PCM_BYPASS | I2S_TDM_EN)
#define I2S_FORMAT1 (BIT(29) | 31u << 24 | 63u << 18 | 31u << 13 | 127u)
#define I2S_FORMAT1_WANTED I2S_FORMAT1_OF(31u)
#define I2S_FORMAT1_OF(n) (BIT(29) | (n) << 24 | (n) << 18 | (n) << 13 | (n))
/* RX_CLKM and TX_CLKM */
#define I2S_CLK_ACTIVE BIT(26)
#define I2S_CLK_EN BIT(29)
/* The first two channels, and no more in all */
#define I2S_CHANNELS 0xf0003u
#define I2S_CHANNELS_WANTED 0x10003u

static const reg i2s_regs[] = {
    {I2S_RX_CONF, 1, PLAIN, 0x9600, 0x1fffaf, "I2S_RX_CONF_REG"},
    {I2S_TX_CONF, 1, PLAIN, 0xb200, 0xf1fbfef, "I2S_TX_CONF_REG"},
    {I2S_RX_CONF1, 1, PLAIN, I2S_FORMAT1_OF(15u) - 15 + (6 << 7), 0x3fffffff, "I2S_RX_CONF1_REG"},
    {I2S_TX_CONF1, 1, PLAIN, BIT(30) | (I2S_FORMAT1_OF(15u) - 15 + (6 << 7)), 0x7fffffff, "I2S_TX_CONF1_REG"},
    {I2S_RX_CLKM, 1, PLAIN, 2, 0x1c0000ff, "I2S_RX_CLKM_CONF_REG"},
    {I2S_TX_CLKM, 1, PLAIN, 2, 0x3c0000ff, "I2S_TX_CLKM_CONF_REG"},
    {I2S_RX_DIV, 1, PLAIN, 0x200, 0xfffffff, "I2S_RX_CLKM_DIV_CONF_REG"},
    {I2S_TX_DIV, 1, PLAIN, 0x200, 0xfffffff, "I2S_TX_CLKM_DIV_CONF_REG"},
    {I2S_RX_TDM, 1, PLAIN, 0xffff, 0xfffff, "I2S_RX_TDM_CTRL_REG"},
    {I2S_TX_TDM, 1, PLAIN, 0xffff, 0xfffff, "I2S_TX_TDM_CTRL_REG"},
    {I2S_RXEOF, 1, PLAIN, 0x40, 0xfff, "I2S_RXEOF_NUM_REG"},
    {I2S_STATE, 1, SHOWN, 0, 0, "I2S_STATE_REG"},
};

/* All lines rest low. */
static output i2s_output(void) {
    return (output){true, true, false};
}

/* TRM 29.6: the clock of a unit in Hz, or 0 */
static double i2s_clock(nh_part *p, const chip *c, int clkm, int div) {
    uint32_t conf = c->i2s.r[clkm], fraction = c->i2s.r[div];
    static const double sources[] = {40e6, 240e6, 160e6};
    if (!(conf & I2S_CLK_ACTIVE) || (conf >> 27 & 3) == 3) {
        nh_fault(p, "I2S is started without the clock of its %s", clkm == I2S_TX_CLKM ? "sender" : "receiver");
        return 0;
    }
    uint32_t n = conf & 0xff, z = fraction & 0x1ff, y = fraction >> 9 & 0x1ff, x = fraction >> 18 & 0x1ff;
    n = n == 0 ? 256 : n == 1 ? 2 : n;
    double a = (x + 1) * z + y, b = fraction >> 27 & 1 ? a - z : z;
    return sources[conf >> 27 & 3] / (n + (a > 0 ? b / a : 0));
}

static bool i2s_format(const chip *c, int conf, int conf1, int tdm) {
    const uint32_t *r = c->i2s.r;
    return (r[conf] & I2S_FORMAT) == I2S_FORMAT_WANTED && (r[conf1] & I2S_FORMAT1) == I2S_FORMAT1_WANTED &&
           (r[tdm] & I2S_CHANNELS) == I2S_CHANNELS_WANTED;
}

/* With nothing left the sender says the last frame again (TRM 29.8.1). */
static void i2s_send(nh_part *p, chip *c) {
    uint32_t word;
    while (c->i2s.count < I2S_FIFO && dma_fetch(p, c, DMA_FOR_I2S, &word))
        c->i2s.fifo[(c->i2s.first + c->i2s.count++) % I2S_FIFO] = word;
    for (int i = 0; i < 2 && c->i2s.count >= (uint32_t)(2 - i); i++) {
        c->i2s.last[i] = c->i2s.fifo[c->i2s.first];
        c->i2s.first = (c->i2s.first + 1) % I2S_FIFO;
        c->i2s.count--;
    }
    nh_msg m = nh_sound_frame(c->i2s.last[0], c->i2s.last[1], 32, c->i2s.bit_ps);
    nh_send(p, I2S_PORT, &m);
    c->i2s.waiting++;
}

static void i2s_start(nh_part *p, chip *c) {
    const uint32_t *r = c->i2s.r;
    if (c->i2s.waiting) {
        nh_fault(p, "I2S is started before it has sent its last frame (I2S_TX_IDLE)");
        return;
    }
    if (c->i2s.stale & BIT(1))
        nh_fault(p, "I2S is started, but its settings wait for I2S_TX_UPDATE (TRM 29.9)");
    if (r[I2S_TX_CONF] & (I2S_SLAVE_MOD | I2S_STOP) || !i2s_format(c, I2S_TX_CONF, I2S_TX_CONF1, I2S_TX_TDM)) {
        refuse(p, "I2S that sends other than as a controller, without I2S_TX_STOP_EN, two channels of 32 bits after "
                  "Philips");
        return;
    }
    double clock = i2s_clock(p, c, I2S_TX_CLKM, I2S_TX_DIV);
    uint32_t divider = (r[I2S_TX_CONF1] >> 7 & 63) + 1;
    if (divider == 2 || !(r[I2S_TX_CLKM] & I2S_CLK_EN))
        nh_fault(p, "I2S is started %s",
                 divider == 2 ? "with I2S_TX_BCK_DIV_NUM = 1 (TRM 29.6)" : "without I2S_CLK_EN");
    if (!clock)
        return;
    c->i2s.bit_ps = (uint32_t)(1e12 * divider / clock + 0.5);
    int pins[4] = {pin_sends(c, SIGNAL_I2SO_BCK), pin_sends(c, SIGNAL_I2S_SD), pin_hears(p, c, SIGNAL_I2S_SD),
                   pin_sends(c, SIGNAL_I2SO_WS)};
    if (pins[0] == NH_NOWHERE || pins[3] == NH_NOWHERE) {
        nh_fault(p, "I2S sends, but no pin puts out its clocks");
        return;
    }
    nh_attach(p, I2S_PORT, NH_I2S, pins);
    i2s_send(p, c);
    i2s_send(p, c); /* waits behind it, so that there is no gap */
}

static void i2s_sent(nh_part *p, chip *c) {
    c->i2s.waiting--;
    if (c->i2s.r[I2S_TX_CONF] & I2S_START)
        i2s_send(p, c);
}

static void i2s_heard(nh_part *p, chip *c, const nh_msg *m) {
    bool begun = c->i2s.hears;
    c->i2s.hears = c->i2s.r[I2S_RX_CONF] & I2S_START;
    if (!begun || !c->i2s.hears)
        return;
    for (int i = 0; i < 2; i++) {
        bool eof = c->i2s.words++ == c->i2s.r[I2S_RXEOF];
        c->i2s.words = eof ? 0 : c->i2s.words;
        dma_store(p, c, DMA_FOR_I2S, nh_sample(m, i), eof);
    }
}

static void i2s_listen(nh_part *p, chip *c) {
    const uint32_t *r = c->i2s.r;
    if (c->i2s.stale & BIT(0))
        nh_fault(p, "I2S listens, but its settings wait for I2S_RX_UPDATE (TRM 29.10)");
    if (!(r[I2S_RX_CONF] & I2S_SLAVE_MOD) || !(r[I2S_TX_CONF] & I2S_SIG_LOOPBACK) || r[I2S_RX_CONF] & 3 * I2S_STOP ||
        !i2s_format(c, I2S_RX_CONF, I2S_RX_CONF1, I2S_RX_TDM))
        refuse(p, "I2S that receives other than with the clocks of its sender, always, two channels of 32 bits after "
                  "Philips");
    double clock = i2s_clock(p, c, I2S_RX_CLKM, I2S_RX_DIV);
    double sender = i2s_clock(p, c, I2S_TX_CLKM, I2S_TX_DIV) / ((r[I2S_TX_CONF1] >> 7 & 63) + 1);
    if (clock < 8 * sender)
        nh_fault(p, "the receiver of I2S needs 8 periods of its clock for one of BCK (TRM 29.6)");
    c->i2s.words = 0;
    c->i2s.hears = !c->i2s.waiting;
}

static uint32_t i2s_reads(const chip *c) {
    return !c->i2s.waiting;
}

static void i2s_wrote(nh_part *p, chip *c, uint32_t at, uint32_t old, uint32_t value) {
    if (at != I2S_RX_CONF && at != I2S_TX_CONF) {
        if (old != value)
            c->i2s.stale |=
                at == I2S_RXEOF || at % 2 == 0 ? BIT(0) : BIT(1); /* even for the receiver, odd for the sender */
        return;
    }
    bool sends = at == I2S_TX_CONF;
    uint32_t own = sends ? BIT(1) : BIT(0);
    c->i2s.r[at] = value & ~I2S_ONCE;
    if ((old ^ value) & ~(I2S_ONCE | I2S_START))
        c->i2s.stale |= own;
    if (value & I2S_UPDATE)
        c->i2s.stale &= ~own;
    if (sends && value & I2S_FIFO_RESET)
        c->i2s.count = 0;
    if (value & ~old & I2S_START && sends)
        i2s_start(p, c);
    else if (value & ~old & I2S_START)
        i2s_listen(p, c);
}

static void i2s_reset(nh_part *p, chip *c) {
    static const int none[4] = {NH_NOWHERE, NH_NOWHERE, NH_NOWHERE, NH_NOWHERE};
    if (c->i2s.waiting)
        nh_attach(p, I2S_PORT, NH_NO_PORT, none);
    c->i2s.waiting = c->i2s.count = c->i2s.words = c->i2s.stale = 0;
    c->i2s.last[0] = c->i2s.last[1] = 0;
    c->i2s.hears = false;
}
