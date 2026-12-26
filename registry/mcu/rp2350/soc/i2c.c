/* i2c.c - I2C0 and I2C1, the DW_apb_i2c by Synopsys (DS 12.2), as controllers with addresses of seven bits, bit by bit
 * on the wires.
 *
 * Its clock is clk_sys. SCL is watched, not assumed: the high time counts from the moment the wire is high, and
 * whoever holds it low stretches it. SDA is read when SCL rises: a target may not move it before SCL falls. Left out
 * and refused: the unit as a target, addresses of ten bits, general call and START byte. The filter for spikes only
 * lengthens the high time, as the wires of the runtime have none. */

enum {
    IC_CON = 0x00,
    IC_TAR = 0x04,
    IC_SAR = 0x08,
    IC_DATA_CMD = 0x10,
    IC_SS_SCL_HCNT = 0x14,
    IC_SS_SCL_LCNT = 0x18,
    IC_FS_SCL_HCNT = 0x1c,
    IC_FS_SCL_LCNT = 0x20,
    IC_INTR_STAT = 0x2c,
    IC_INTR_MASK = 0x30,
    IC_RAW_INTR_STAT = 0x34,
    IC_RX_TL = 0x38,
    IC_TX_TL = 0x3c,
    IC_CLR_INTR = 0x40,
    IC_CLR_RX_UNDER = 0x44,
    IC_CLR_GEN_CALL = 0x68,
    IC_ENABLE = 0x6c,
    IC_STATUS = 0x70,
    IC_TXFLR = 0x74,
    IC_RXFLR = 0x78,
    IC_SDA_HOLD = 0x7c,
    IC_TX_ABRT_SOURCE = 0x80,
    IC_SLV_DATA_NACK_ONLY = 0x84,
    IC_DMA_CR = 0x88,
    IC_DMA_TDLR = 0x8c,
    IC_DMA_RDLR = 0x90,
    IC_SDA_SETUP = 0x94,
    IC_ACK_GENERAL_CALL = 0x98,
    IC_ENABLE_STATUS = 0x9c,
    IC_FS_SPKLEN = 0xa0,
    IC_CLR_RESTART_DET = 0xa8,
    IC_COMP_PARAM_1 = 0xf4,
    IC_COMP_VERSION = 0xf8,
    IC_COMP_TYPE = 0xfc,
};
/* IC_CON */
#define CON_MASTER BIT(0)
#define CON_SPEED (3u << 1)
#define CON_SPEED_STANDARD (1u << 1)
#define CON_TEN_BITS BIT(4)
#define CON_RESTART BIT(5)
#define CON_NO_SLAVE BIT(6)
#define CON_TX_EMPTY BIT(8)
#define CON_HOLD_FULL BIT(9)
#define TAR_SPECIAL BIT(11)
/* IC_DATA_CMD */
#define CMD_READ BIT(8)
#define CMD_STOP BIT(9)
#define CMD_RESTART BIT(10)
#define CMD_FIRST BIT(11)
/* IC_ENABLE */
#define EN_ON BIT(0)
#define EN_ABORT BIT(1)
#define EN_BLOCK BIT(2)
/* Interrupts */
#define IC_RX_UNDER BIT(0)
#define IC_RX_OVER BIT(1)
#define IC_RX_FULL BIT(2)
#define IC_TX_OVER BIT(3)
#define IC_TX_EMPTY BIT(4)
#define IC_RD_REQ BIT(5)
#define IC_TX_ABRT BIT(6)
#define IC_RX_DONE BIT(7)
#define IC_ACTIVITY BIT(8)
#define IC_STOP_DET BIT(9)
#define IC_START_DET BIT(10)
#define IC_GEN_CALL BIT(11)
#define IC_RESTART_DET BIT(12)
/* IC_TX_ABRT_SOURCE */
#define ABRT_ADDRESS BIT(0)
#define ABRT_DATA BIT(3)
#define ABRT_NO_MASTER BIT(11)
#define ABRT_LOST BIT(12)
#define ABRT_USER BIT(16)

enum { S_SDA, S_SCL };
#define I2C_SIGNAL(n, which) (SIG_I2C0_SDA + 2 * (n) + (which))
#define I2C_NAME blocks[B_I2C0 + n].name
enum { I2C_DEEP = 16 };

/* What goes on. A pulse of SCL is low, rises and is high; WAITS: SCL is low until the program goes on. */
enum { I2C_FREE, I2C_STARTS, I2C_WAITS, I2C_LOW, I2C_PLACED, I2C_RISES, I2C_HIGH };
/* What a pulse is for */
enum { FOR_BIT, FOR_START, FOR_STOP };

static bool i2c_slow(const i2c *s) {
    return (s->con & CON_SPEED) == CON_SPEED_STANDARD;
}
static uint32_t i2c_high(const i2c *s) {
    return i2c_slow(s) ? s->ss_high : s->fs_high;
}
static uint32_t i2c_low(const i2c *s) {
    return i2c_slow(s) ? s->ss_low : s->fs_low;
}

static uint32_t i2c_raw(const i2c *s) {
    bool on = s->enable & EN_ON, active = s->state != I2C_FREE;
    bool empty = s->tx.filled <= s->tx_level && !(s->con & CON_TX_EMPTY && s->working);
    return s->raw | (s->rx.filled > s->rx_level ? IC_RX_FULL : 0) | (empty && (on || active) ? IC_TX_EMPTY : 0);
}
static void i2c_tell(nh_part *p, chip *c, int n) {
    irq_line(p, c, IRQ_I2C0 + n, i2c_raw(&c->i2c[n]) & c->i2c[n].mask);
}

/* The unit only pulls down. */
static wire i2c_out(const chip *c, int n, int signal) {
    return (wire){false, signal == S_SDA ? c->i2c[n].pull_sda : c->i2c[n].pull_scl};
}
static void i2c_pull(nh_part *p, chip *c, int n, bool scl, bool sda) {
    i2c *s = &c->i2c[n];
    bool other_scl = s->pull_scl != scl, other_sda = s->pull_sda != sda;
    s->pull_scl = scl;
    s->pull_sda = sda;
    if (other_sda)
        signal_out(p, c, I2C_SIGNAL(n, S_SDA));
    if (other_scl)
        signal_out(p, c, I2C_SIGNAL(n, S_SCL));
}
static void i2c_waits(chip *c, int n, uint64_t cycles) {
    wait_cycle(c, WAIT_I2C0 + n, c->cycle + cycles);
}

/* DS table on IC_RAW_INTR_STAT: both FIFOs stay empty until IC_CLR_TX_ABRT is read. */
static void i2c_aborts(i2c *s, uint32_t source) {
    s->source = (s->source & 0x7fffff) | source | (uint32_t)s->tx.filled << 23;
    s->raw |= IC_TX_ABRT;
    s->tx.filled = s->rx.filled = 0;
    s->working = false;
}

/* SCL goes low, for a bit or a condition. DS table 1105: SDA follows after IC_SDA_TX_HOLD. */
static void i2c_pulse(nh_part *p, chip *c, int n, int job) {
    i2c *s = &c->i2c[n];
    s->state = I2C_LOW;
    s->job = (uint8_t)job;
    i2c_pull(p, c, n, true, s->pull_sda);
    i2c_waits(c, n, s->hold & 0xffff ? s->hold & 0xffff : 1);
}

static bool i2c_gives(const i2c *s) { /* the present byte goes out */
    return s->addresses || !(s->command & CMD_READ);
}
static bool i2c_turns(const i2c *s) { /* the next command begins with an address */
    uint32_t next = s->tx.word[s->tx.first];
    return next & CMD_RESTART || (next ^ s->command) & CMD_READ;
}

static void i2c_byte(nh_part *p, chip *c, int n, bool address) {
    i2c *s = &c->i2c[n];
    s->addresses = address;
    s->shift = (uint8_t)(address ? (s->tar & 0x7f) << 1 | (s->command & CMD_READ ? 1 : 0) : s->command);
    s->bit = 0;
    i2c_pulse(p, c, n, FOR_BIT);
}
static void i2c_fetch(i2c *s) {
    s->command = (uint16_t)fifo_take(&s->tx);
    s->working = true;
}

/* ESTIMATE: a transfer waits for a bus on which both lines have been high for the time that DS 12.2.17 names under
 * IC_SS_SCL_HCNT, or for that of table 1105 since a STOP; what it does with a line that somebody holds is not said. */
static void i2c_begin(nh_part *p, chip *c, int n) {
    i2c *s = &c->i2c[n];
    if (!(s->enable & EN_ON) || s->enable & EN_BLOCK || !s->tx.filled)
        return;
    if (!(s->con & CON_MASTER)) {
        i2c_aborts(s, ABRT_NO_MASTER);
        return;
    }
    if (s->free_at == NEVER) {
        if (!c->io.with[I2C_SIGNAL(n, S_SDA)] || !c->io.with[I2C_SIGNAL(n, S_SCL)])
            nh_fault(p, "%s is to begin a transfer, but no pin has its %s (function 3)", I2C_NAME,
                     c->io.with[I2C_SIGNAL(n, S_SDA)] ? "SCL" : "SDA");
        return;
    }
    if (c->cycle < s->free_at) {
        wait_cycle(c, WAIT_I2C0 + n, s->free_at);
        return;
    }
    if (i2c_low(s) <= s->spikes + 7 || i2c_high(s) <= s->spikes + 5)
        nh_fault(p,
                 "%s is set to SCL low for %u and high for %u cycles; with IC_FS_SPKLEN = %u they must be more than "
                 "%u and %u (DS 12.2.14.1)",
                 I2C_NAME, (unsigned)i2c_low(s), (unsigned)i2c_high(s), (unsigned)s->spikes, (unsigned)s->spikes + 7,
                 (unsigned)s->spikes + 5);
    if ((s->hold & 0xffff) + 1 > i2c_low(s))
        nh_fault(p, "IC_SDA_TX_HOLD of %s is %u, longer than SCL is low (DS table on IC_SDA_HOLD)", I2C_NAME,
                 (unsigned)(s->hold & 0xffff));
    i2c_fetch(s);
    s->raw |= IC_ACTIVITY;
    s->state = I2C_STARTS;
    i2c_pull(p, c, n, false, true);
    i2c_waits(c, n, i2c_high(s));
}

/* SCL is low, and what comes next may depend on the program: whether a byte read is acknowledged, before its ninth
 * bit (DS figures 82 and 88), and what follows a byte. */
static void i2c_goes_on(nh_part *p, chip *c, int n) {
    i2c *s = &c->i2c[n];
    bool ends = s->command & CMD_STOP || s->enable & EN_ABORT;
    if (s->bit == 8) {
        if (s->arrived) { /* DS table on IC_CON: held until there is room */
            if (s->rx.filled >= I2C_DEEP)
                return;
            fifo_add(&s->rx, s->shift | (s->first ? CMD_FIRST : 0));
            s->arrived = s->first = false;
        }
        s->working = false;
        if (!ends && !s->tx.filled)
            return;
        s->acknowledges = !ends && !i2c_turns(s);
        i2c_pulse(p, c, n, FOR_BIT);
        return;
    }
    if (ends) {
        i2c_pulse(p, c, n, FOR_STOP);
    } else if (s->tx.filled && !(s->enable & EN_BLOCK)) {
        if (i2c_turns(s)) {
            i2c_pulse(p, c, n, s->con & CON_RESTART ? FOR_START : FOR_STOP);
        } else {
            i2c_fetch(s);
            i2c_byte(p, c, n, false);
        }
    }
}

/* A bit is through: SCL has been high for long enough, or another controller has pulled it down. */
static void i2c_bit_over(nh_part *p, chip *c, int n) {
    i2c *s = &c->i2c[n];
    s->bit++;
    bool decides = s->bit == 8 && !i2c_gives(s);
    if (s->bit < 9 && !decides) {
        i2c_pulse(p, c, n, FOR_BIT);
        return;
    }
    s->state = I2C_WAITS;
    wait_cycle(c, WAIT_I2C0 + n, NEVER);
    i2c_pull(p, c, n, true, s->pull_sda);
    if (decides) {
        s->arrived = true;
        if (s->rx.filled >= I2C_DEEP && !(s->con & CON_HOLD_FULL)) {
            s->raw |= IC_RX_OVER;
            s->arrived = false;
        }
    } else if (i2c_gives(s) && s->refused) {
        i2c_aborts(s, s->addresses ? ABRT_ADDRESS : ABRT_DATA);
        s->command |= CMD_STOP;
    } else if (s->addresses) {
        s->first = true;
        i2c_byte(p, c, n, false);
        return;
    } else {
        s->working = false;
    }
    i2c_goes_on(p, c, n);
}

static void i2c_leaves(nh_part *p, chip *c, int n) {
    i2c *s = &c->i2c[n];
    s->state = I2C_FREE;
    s->working = s->arrived = false;
    wait_cycle(c, WAIT_I2C0 + n, NEVER);
    i2c_pull(p, c, n, false, false);
    if (s->enable & EN_ABORT) {
        s->enable &= ~EN_ABORT;
        i2c_aborts(s, ABRT_USER);
    }
    if (!(s->enable & EN_ON))
        s->raw &= ~(IC_RX_UNDER | IC_RX_OVER | IC_TX_OVER | IC_ACTIVITY);
}

static bool i2c_sda_low(const i2c *s) { /* what this unit wants of SDA for the pulse */
    if (s->job != FOR_BIT)
        return s->job == FOR_STOP;
    if (s->bit < 8)
        return i2c_gives(s) && !(s->shift >> (7 - s->bit) & 1);
    return !i2c_gives(s) && s->acknowledges;
}

static void i2c_rises(nh_part *p, chip *c, int n);

static void i2c_due(nh_part *p, chip *c, int n) {
    i2c *s = &c->i2c[n];
    wait_cycle(c, WAIT_I2C0 + n, NEVER);
    switch (s->state) {
    case I2C_FREE:
        i2c_begin(p, c, n);
        break;
    case I2C_STARTS:
        i2c_byte(p, c, n, true);
        break;
    case I2C_LOW: {
        /* DS 12.2.14.1: low for LCNT + 1 */
        uint32_t held = s->hold & 0xffff ? s->hold & 0xffff : 1, low = i2c_low(s) + 1;
        s->state = I2C_PLACED;
        i2c_pull(p, c, n, true, i2c_sda_low(s));
        i2c_waits(c, n, low > held ? low - held : 1);
        break;
    }
    case I2C_PLACED:
        s->state = I2C_RISES;
        i2c_pull(p, c, n, false, s->pull_sda);
        /* ESTIMATE: no document says what it does when it has not seen SCL low, as with INOVER of its pin. */
        if (s->state == I2C_RISES && s->scl)
            i2c_rises(p, c, n);
        break;
    case I2C_HIGH:
        if (s->job == FOR_BIT) {
            i2c_bit_over(p, c, n);
        } else if (s->job == FOR_START) {
            i2c_fetch(s);
            s->state = I2C_STARTS;
            i2c_pull(p, c, n, false, true);
            i2c_waits(c, n, i2c_high(s));
        } else {
            i2c_leaves(p, c, n);
        }
        break;
    }
    i2c_tell(p, c, n);
}

static void i2c_rises(nh_part *p, chip *c, int n) {
    i2c *s = &c->i2c[n];
    s->state = I2C_HIGH;
    bool wants_high = s->job == FOR_START || (s->job == FOR_BIT && s->bit < 8 && i2c_gives(s) && !s->pull_sda);
    if (wants_high && !s->sda) { /* DS 12.2.8 */
        s->enable &= ~EN_ABORT;
        i2c_leaves(p, c, n);
        i2c_aborts(s, ABRT_LOST);
        return;
    }
    if (s->job == FOR_BIT) {
        if (s->bit == 8)
            s->refused = s->sda;
        else if (!i2c_gives(s))
            s->shift = (uint8_t)(s->shift << 1 | s->sda);
        /* DS 12.2.14.1: high for HCNT + IC_FS_SPKLEN + 7 */
        i2c_waits(c, n, i2c_high(s) + s->spikes + 7);
    } else {
        i2c_waits(c, n, s->job == FOR_START && i2c_slow(s) ? i2c_low(s) : i2c_high(s)); /* DS table 1105 */
    }
}

/* Something has become of the lines as the pads show them. */
static void i2c_in(nh_part *p, chip *c, int n) {
    i2c *s = &c->i2c[n];
    bool scl = signal_in(c, I2C_SIGNAL(n, S_SCL)), sda = signal_in(c, I2C_SIGNAL(n, S_SDA));
    bool clocks = scl != s->scl, stops = scl && s->scl && sda && !s->sda, starts = scl && s->scl && !sda && s->sda;
    if (!clocks && sda == s->sda)
        return;
    s->scl = scl;
    s->sda = sda;
    if (s->enable & EN_ON)
        s->raw |= (starts ? IC_START_DET : 0) | (stops ? IC_STOP_DET : 0);
    s->free_at = !scl || !sda ? NEVER : c->cycle + (stops ? i2c_low(s) : i2c_high(s) + 10);
    if (s->state == I2C_FREE)
        i2c_begin(p, c, n);
    else if (clocks && scl && s->state == I2C_RISES)
        i2c_rises(p, c, n);
    else if (clocks && !scl && s->state == I2C_HIGH && s->job == FOR_BIT)
        i2c_bit_over(p, c, n);
    i2c_tell(p, c, n);
}

/* -------------------------------------------------------------- registers */

static void i2c_reset(nh_part *p, chip *c, int n) {
    i2c *s = &c->i2c[n];
    *s = (i2c){.con = 0x65,
               .tar = 0x55,
               .sar = 0x55,
               .ss_high = 0x28,
               .ss_low = 0x2f,
               .fs_high = 6,
               .fs_low = 13,
               .mask = 0x8ff,
               .hold = 1,
               .setup = 0x64,
               .general = 1,
               .spikes = 7,
               .free_at = NEVER};
    wait_cycle(c, WAIT_I2C0 + n, NEVER);
    signal_out(p, c, I2C_SIGNAL(n, S_SDA));
    signal_out(p, c, I2C_SIGNAL(n, S_SCL));
    s->sda = signal_in(c, I2C_SIGNAL(n, S_SDA));
    s->scl = signal_in(c, I2C_SIGNAL(n, S_SCL));
    s->free_at = s->sda && s->scl ? c->cycle + i2c_high(s) + 10 : NEVER;
    irq_line(p, c, IRQ_I2C0 + n, false);
}

static uint32_t i2c_status(const i2c *s) {
    bool active = s->state != I2C_FREE;
    return (active ? BIT(0) | BIT(5) : 0) | (s->tx.filled < I2C_DEEP ? BIT(1) : 0) | (s->tx.filled ? 0 : BIT(2)) |
           (s->rx.filled ? BIT(3) : 0) | (s->rx.filled >= I2C_DEEP ? BIT(4) : 0);
}

/* The registers that only hold what was written, with the bits that they have; NULL for others */
static uint32_t *i2c_word(i2c *s, uint32_t reg, uint32_t *bits, bool *resting) {
    *resting = true;
    *bits = 0xffff;
    switch (reg) {
    case IC_CON:
        *bits = 0x3ff;
        return &s->con;
    case IC_TAR:
        *bits = 0xfff;
        return &s->tar;
    case IC_SAR:
        *bits = 0x3ff;
        return &s->sar;
    case IC_SS_SCL_HCNT:
        return &s->ss_high;
    case IC_SS_SCL_LCNT:
        return &s->ss_low;
    case IC_FS_SCL_HCNT:
        return &s->fs_high;
    case IC_FS_SCL_LCNT:
        return &s->fs_low;
    case IC_SDA_HOLD:
        *bits = 0xffffff;
        return &s->hold;
    case IC_SLV_DATA_NACK_ONLY:
        *bits = 1;
        return &s->nack_only;
    case IC_SDA_SETUP:
        *bits = 0xff;
        return &s->setup;
    case IC_FS_SPKLEN:
        *bits = 0xff;
        return &s->spikes;
    }
    *resting = false;
    switch (reg) {
    case IC_INTR_MASK:
        *bits = 0x1fff;
        return &s->mask;
    case IC_RX_TL:
        *bits = 0xff;
        return &s->rx_level;
    case IC_TX_TL:
        *bits = 0xff;
        return &s->tx_level;
    case IC_DMA_CR:
        *bits = 3;
        return &s->dma;
    case IC_DMA_TDLR:
        *bits = 15;
        return &s->dma_tx;
    case IC_DMA_RDLR:
        *bits = 15;
        return &s->dma_rx;
    case IC_ACK_GENERAL_CALL:
        *bits = 1;
        return &s->general;
    }
    return NULL;
}

/* DS table 1107: the registers that forget something when they are read, in the order of their addresses */
static uint32_t i2c_forgets(uint32_t reg) {
    static const uint32_t bits[] = {IC_RX_UNDER, IC_RX_OVER,  IC_TX_OVER,  IC_RD_REQ,    IC_TX_ABRT,
                                    IC_RX_DONE,  IC_ACTIVITY, IC_STOP_DET, IC_START_DET, IC_GEN_CALL};
    return reg == IC_CLR_INTR                                 ? 0x1fff
           : reg == IC_CLR_RESTART_DET                        ? IC_RESTART_DET
           : reg >= IC_CLR_RX_UNDER && reg <= IC_CLR_GEN_CALL ? bits[(reg - IC_CLR_RX_UNDER) / 4]
                                                              : 0;
}

static uint32_t i2c_read(nh_part *p, chip *c, int n, uint32_t reg) {
    i2c *s = &c->i2c[n];
    uint32_t bits = i2c_forgets(reg), word;
    bool resting;
    if (bits) {
        s->raw &= ~bits;
        if (s->state != I2C_FREE)
            s->raw |= bits & IC_ACTIVITY;
        if (bits & IC_TX_ABRT)
            s->source = 0;
        i2c_tell(p, c, n);
        return 0;
    }
    if (reg == IC_DATA_CMD) {
        if (!s->rx.filled) {
            nh_fault(p, "%s is read (IC_DATA_CMD) while nothing has come (RFNE = 0)", I2C_NAME);
            s->raw |= IC_RX_UNDER;
            i2c_tell(p, c, n);
            return 0;
        }
        word = fifo_take(&s->rx);
        if (s->state == I2C_WAITS)
            i2c_goes_on(p, c, n);
        i2c_tell(p, c, n);
        return word;
    }
    stays(p, c, NEVER);
    const uint32_t *held = i2c_word(s, reg, &bits, &resting);
    if (held)
        return *held;
    switch (reg) {
    case IC_INTR_STAT:
        return i2c_raw(s) & s->mask;
    case IC_RAW_INTR_STAT:
        return i2c_raw(s);
    case IC_ENABLE:
        return s->enable;
    case IC_STATUS:
        return i2c_status(s);
    case IC_TXFLR:
        return s->tx.filled;
    case IC_RXFLR:
        return s->rx.filled;
    case IC_TX_ABRT_SOURCE:
        return s->source;
    case IC_ENABLE_STATUS:
        return s->enable & EN_ON || s->state != I2C_FREE;
    case IC_COMP_PARAM_1:
        return 0;
    case IC_COMP_VERSION:
        return 0x3230312a;
    case IC_COMP_TYPE:
        return 0x44570140;
    }
    return no_register(p, I2C_NAME, reg);
}

static void i2c_switch(nh_part *p, chip *c, int n, uint32_t value) {
    i2c *s = &c->i2c[n];
    bool was = s->enable & EN_ON, now = value & EN_ON;
    if (now && !was) {
        if (!(s->con & CON_NO_SLAVE))
            refuse(p, "I2C as a target (IC_SLAVE_DISABLE = 0 in IC_CON)");
        if (s->con & CON_TEN_BITS)
            refuse(p, "I2C with addresses of ten bits (IC_10BITADDR_MASTER in IC_CON)");
        if (s->tar & TAR_SPECIAL)
            refuse(p, "the general call and the START byte of I2C (SPECIAL in IC_TAR)");
        if (!(s->con & CON_SPEED) || (s->con & CON_SPEED) == CON_SPEED)
            nh_fault(p, "%s is switched on with SPEED = %u in IC_CON: there are only 1 and 2", I2C_NAME,
                     (unsigned)(s->con & CON_SPEED) >> 1);
    }
    /* The program cannot take back an ABORT. */
    s->enable = (value & (EN_ON | EN_BLOCK)) | (now && value & EN_ABORT ? EN_ABORT : s->enable & EN_ABORT);
    if (!now) {
        s->tx.filled = s->rx.filled = 0;
        if (s->state == I2C_FREE)
            s->raw &= ~(IC_RX_UNDER | IC_RX_OVER | IC_TX_OVER | IC_ACTIVITY);
    }
    if (s->enable & EN_ABORT && s->state == I2C_FREE) { /* ESTIMATE: with nothing to abort it is over at once */
        s->enable &= ~EN_ABORT;
        i2c_aborts(s, ABRT_USER);
    }
}

static void i2c_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    i2c *s = &c->i2c[n];
    uint32_t bits;
    bool resting;
    uint32_t *held = i2c_word(s, reg, &bits, &resting);
    if (held) {
        if (resting && s->enable & EN_ON) {
            nh_fault(p, "a register of %s (offset 0x%02x) is written while IC_ENABLE is 1, which has no effect",
                     I2C_NAME, (unsigned)reg);
            return;
        }
        value = put(*held, value, how) & bits;
        uint32_t least = reg == IC_SS_SCL_HCNT || reg == IC_FS_SCL_HCNT   ? 6
                         : reg == IC_SS_SCL_LCNT || reg == IC_FS_SCL_LCNT ? 8
                         : reg == IC_FS_SPKLEN                            ? 1
                                                                          : 0;
        if ((reg == IC_RX_TL || reg == IC_TX_TL) && value > I2C_DEEP)
            value = I2C_DEEP;
        *held = value < least ? least : value;
        i2c_tell(p, c, n);
        return;
    }
    if (reg == IC_ENABLE) {
        i2c_switch(p, c, n, put(s->enable, value, how));
    } else if (reg == IC_DATA_CMD) {
        if (!(s->enable & EN_ON)) {
            nh_fault(p, "%s gets a command (IC_DATA_CMD) while IC_ENABLE is 0: it is lost", I2C_NAME);
            return;
        }
        if (s->raw & IC_TX_ABRT)
            return; /* the FIFO is held empty */
        if (s->tx.filled >= I2C_DEEP) {
            nh_fault(p, "%s gets a command (IC_DATA_CMD) while there is no room (TFNF = 0): it is lost", I2C_NAME);
            s->raw |= IC_TX_OVER;
        } else {
            fifo_add(&s->tx, value & 0x7ff);
        }
    } else {
        if (!i2c_forgets(reg))
            i2c_read(p, c, n, reg); /* for its complaint; the others only show something */
        return;
    }
    if (s->state == I2C_FREE)
        i2c_begin(p, c, n);
    else if (s->state == I2C_WAITS)
        i2c_goes_on(p, c, n);
    i2c_tell(p, c, n);
}

static const block_kind i2c_kind = {.read = i2c_read, .write = i2c_write, .reset = i2c_reset};
