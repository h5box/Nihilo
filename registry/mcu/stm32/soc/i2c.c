/* i2c.c - I2C1 to I2C4 as controllers of the bus (RM chapter 39), bit by bit at their pins, for the
 * targets of a device decode the wires.
 *
 * Times follow RM 39.4.9: an edge that the block sees comes late by its filters and by three periods of
 * its clock, and SCLL and SCLH are counted from there. DS table 82 gives 50 to 90 ns for the analog
 * filter; here it is always 70 ns.
 *
 * Left out and refused: being a target, once another controller calls, 10 bits of address, SMBus with its timeouts and
 * checksum, waking up from Stop. */

enum {
    I2C_CR1 = 0x00,
    I2C_CR2 = 0x04,
    I2C_OAR1 = 0x08,
    I2C_OAR2 = 0x0c,
    I2C_TIMINGR = 0x10,
    I2C_TIMEOUTR = 0x14,
    I2C_ISR = 0x18,
    I2C_ICR = 0x1c,
    I2C_PECR = 0x20,
    I2C_RXDR = 0x24,
    I2C_TXDR = 0x28,
};
/* CR1 */
#define I2C_PE BIT(0)
#define I2C_TXIE BIT(1)
#define I2C_RXIE BIT(2)
#define I2C_NACKIE BIT(4)
#define I2C_STOPIE BIT(5)
#define I2C_TCIE BIT(6)
#define I2C_ERRIE BIT(7)
#define I2C_ANFOFF BIT(12)
#define I2C_TXDMAEN BIT(14)
#define I2C_RXDMAEN BIT(15)
#define I2C_CR1_REFUSED 0x00ff0000u /* SBC, NOSTRETCH, WUPEN, GCEN, SMBus, PECEN */
/* CR2 */
#define I2C_RD_WRN BIT(10)
#define OWN_ON BIT(15) /* in OAR1 and OAR2 */
#define I2C_START BIT(13)
#define I2C_STOP BIT(14)
#define I2C_NACK BIT(15)
#define I2C_RELOAD BIT(24)
#define I2C_AUTOEND BIT(25)
#define I2C_CR2_REFUSED (BIT(11) | BIT(12) | BIT(26)) /* ADD10, HEAD10R, PECBYTE */
/* ISR */
#define I2C_TXE BIT(0)
#define I2C_TXIS BIT(1)
#define I2C_RXNE BIT(2)
#define I2C_NACKF BIT(4)
#define I2C_STOPF BIT(5)
#define I2C_TC BIT(6)
#define I2C_TCR BIT(7)
#define I2C_BERR BIT(8)
#define I2C_ARLO BIT(9)
#define I2C_BUSY BIT(15)

/* What it is doing. While SCL is low: HOLD waits to change SDA, SETUP to release SCL, ASKS for the
 * program. RISES: SCL is released and somebody may still hold it. */
enum { I2C_IDLE, I2C_BEGINS, I2C_HOLD, I2C_ASKS, I2C_SETUP, I2C_RISES, I2C_HIGH };
/* The clock that is next: 0 to 7 of a byte, its acknowledge, or one of a condition */
enum { ACK_CLOCK = 8, STOP_CLOCK, RESTART_CLOCK };
enum { ADDRESS_BYTE, WRITTEN_BYTE, READ_BYTE };

#define I2C_NAME blocks[i2c_blocks[n]].name
#ifdef CHIP_IS_G0
static const uint8_t i2c_blocks[I2CS] = {B_I2C1, B_I2C2};
static const uint8_t i2c_irqs[I2CS][2] = {{IRQ_I2C1, IRQ_I2C1}, {IRQ_I2C2, IRQ_I2C2}};
static const uint8_t i2c_requests[I2CS] = {DMA_I2C1_RX, DMA_I2C2_RX};
#else
static const uint8_t i2c_blocks[I2CS] = {B_I2C1, B_I2C2, B_I2C3, COMMS_BIG(B_I2C4)};
static const uint8_t i2c_irqs[I2CS][2] = {{IRQ_I2C1_EV, IRQ_I2C1_ER},
                                          {IRQ_I2C2_EV, IRQ_I2C2_ER},
                                          {IRQ_I2C3_EV, IRQ_I2C3_ER},
                                          COMMS_BIG({IRQ_I2C4_EV, IRQ_I2C4_ER})};
static const uint8_t i2c_requests[I2CS] = {DMA_I2C1_RX, DMA_I2C2_RX, DMA_I2C3_RX,
                                           COMMS_BIG(DMA_I2C4_RX)}; /* TX is the next */
#endif

static nh_time i2c_clocks(const chip *c, int n, uint64_t count) {
    return (count * kernel_fs(c, i2c_blocks[n]) + 999) / 1000;
}
/* As many steps of TIMINGR */
static nh_time i2c_steps(const chip *c, int n, uint32_t count) {
    return i2c_clocks(c, n, (uint64_t)count * ((c->comms.i2c[n].timingr >> 28) + 1));
}
static nh_time i2c_late(const chip *c, int n) {
    uint32_t cr1 = c->comms.i2c[n].cr1;
    return i2c_clocks(c, n, 3 + (cr1 >> 8 & 15)) + (cr1 & I2C_ANFOFF ? 0 : 70 * NH_NS);
}
static nh_time i2c_low(const chip *c, int n) {
    return i2c_late(c, n) + i2c_steps(c, n, (c->comms.i2c[n].timingr & 0xff) + 1);
}
static nh_time i2c_high(const chip *c, int n) {
    return i2c_late(c, n) + i2c_steps(c, n, (c->comms.i2c[n].timingr >> 8 & 0xff) + 1);
}

static uint32_t i2c_status(const i2c *b) {
    return b->flags | (b->tx_full ? 0 : I2C_TXE) | (b->busy ? I2C_BUSY : 0);
}

static void i2c_tell(nh_part *p, chip *c, int n) {
    i2c *b = &c->comms.i2c[n];
    uint32_t v = b->flags, on = b->cr1;
    dma_ask(p, c, i2c_requests[n], (on & I2C_RXDMAEN) && (v & I2C_RXNE));
    dma_ask(p, c, i2c_requests[n] + 1, (on & I2C_TXDMAEN) && (v & I2C_TXIS));
    bool calls[2] = {((on & I2C_TXIE) && (v & I2C_TXIS)) || ((on & I2C_RXIE) && (v & I2C_RXNE)) ||
                         ((on & I2C_STOPIE) && (v & I2C_STOPF)) || ((on & I2C_NACKIE) && (v & I2C_NACKF)) ||
                         ((on & I2C_TCIE) && (v & (I2C_TC | I2C_TCR))),
                     (on & I2C_ERRIE) && (v & (I2C_BERR | I2C_ARLO))};
    for (int i = 0; i < 2; i++) {
        if (calls[i] != b->calls[i])
            irq_share(p, c, i2c_irqs[n][i], i, calls[i]);
        b->calls[i] = calls[i];
    }
}

static nh_out i2c_out(chip *c, int n, int signal) {
    const i2c *b = &c->comms.i2c[n];
    if (signal != SIG_SCL && signal != SIG_SDA)
        return NH_Z;
    return level_of(!(signal == SIG_SCL ? b->scl_low : b->sda_low));
}

static void i2c_drive(nh_part *p, chip *c, int n, bool scl_low, bool sda_low) {
    i2c *b = &c->comms.i2c[n];
    bool scl = scl_low != b->scl_low, sda = sda_low != b->sda_low;
    b->scl_low = scl_low;
    b->sda_low = sda_low;
    if (scl)
        pad_out(p, c, i2c_blocks[n], SIG_SCL);
    if (sda)
        pad_out(p, c, i2c_blocks[n], SIG_SDA);
}

static void i2c_goes_on(chip *c, int n, int phase, nh_time after) {
    c->comms.i2c[n].phase = (uint8_t)phase;
    wait_time(c, WAIT_I2C1 + n, after == NEVER ? NEVER : c->now + after);
}

/* It no longer takes part. */
static void i2c_leave(nh_part *p, chip *c, int n) {
    i2c_goes_on(c, n, I2C_IDLE, NEVER);
    i2c_drive(p, c, n, false, false);
}

/* START if somebody waits for it and the bus has been free for long enough */
static void i2c_try_start(nh_part *p, chip *c, int n) {
    i2c *b = &c->comms.i2c[n];
    if (b->phase != I2C_IDLE || !(b->cr1 & I2C_PE) || !(b->cr2 & I2C_START) || b->busy)
        return;
    if (c->now < b->free) {
        i2c_goes_on(c, n, I2C_IDLE, b->free - c->now);
        return;
    }
    i2c_goes_on(c, n, I2C_BEGINS, i2c_high(c, n));
    i2c_drive(p, c, n, false, true);
}

static void i2c_falls(nh_part *p, chip *c, int n) {
    i2c *b = &c->comms.i2c[n];
    b->fell = c->now;
    /* RM 39.4.5: SDADEL steps and one period after the block has seen the edge */
    i2c_goes_on(c, n, I2C_HOLD, i2c_late(c, n) + i2c_steps(c, n, b->timingr >> 16 & 15) + i2c_clocks(c, n, 1));
    i2c_drive(p, c, n, true, b->sda_low);
}

/* At the start of a byte: which clock comes, or -1 if the program has to say something first. */
static int i2c_next(i2c *b) {
    if (b->refused || (b->cr2 & I2C_STOP))
        return STOP_CLOCK;
    if (b->kind == ADDRESS_BYTE)
        return 0;
    if (!b->left) {
        if (b->cr2 & I2C_RELOAD) {
            b->flags |= I2C_TCR;
            return -1;
        }
        /* With TC the program has already written what comes behind the START. */
        if (!(b->flags & I2C_TC) && (b->cr2 & I2C_AUTOEND))
            return STOP_CLOCK;
        if (b->cr2 & I2C_START)
            return RESTART_CLOCK;
        b->flags |= I2C_TC;
        return -1;
    }
    if (b->kind == WRITTEN_BYTE && !b->tx_full) {
        b->flags |= I2C_TXIS;
        return -1;
    }
    return 0;
}

/* Puts the next bit on SDA. */
static void i2c_prepare(nh_part *p, chip *c, int n) {
    i2c *b = &c->comms.i2c[n];
    if (b->clock == 0) {
        int next = i2c_next(b);
        if (next < 0) {
            i2c_goes_on(c, n, I2C_ASKS, NEVER);
            return;
        }
        b->flags &= ~(I2C_TC | I2C_TCR | I2C_TXIS);
        b->clock = (uint8_t)next;
        if (!next && b->kind == WRITTEN_BYTE) {
            b->shift = b->txdr;
            b->tx_full = false;
        }
    }
    bool low = b->clock == STOP_CLOCK;
    if (b->clock < ACK_CLOCK) {
        low = b->kind != READ_BYTE && !(b->shift >> (7 - b->clock) & 1);
    } else if (b->clock == ACK_CLOCK && b->kind == READ_BYTE) {
        if (b->flags & I2C_RXNE) { /* RXDR still holds the byte before */
            i2c_goes_on(c, n, I2C_ASKS, NEVER);
            return;
        }
        b->rxdr = b->shift;
        b->flags |= I2C_RXNE;
        low = b->left > 1 || (b->cr2 & I2C_RELOAD);
    }
    nh_time end = b->fell + i2c_low(c, n), setup = i2c_steps(c, n, (b->timingr >> 20 & 15) + 1);
    i2c_goes_on(c, n, I2C_SETUP, c->now + setup > end ? setup : end - c->now);
    i2c_drive(p, c, n, true, low);
}

/* Another controller begins. It may mean this one as soon as an address of its own is on, and ST's library
 * always switches one on. */
static void i2c_others(nh_part *p, const i2c *b) {
    if ((b->own[0] | b->own[1]) & OWN_ON)
        refuse(p, "I2C with an address of its own (OA1EN, OA2EN) while others call on the bus");
}

/* RM 39.4.17: it wanted a 1 and somebody else has made it a 0. */
static void i2c_lost(nh_part *p, chip *c, int n) {
    i2c *b = &c->comms.i2c[n];
    b->flags |= I2C_ARLO;
    b->cr2 &= ~(I2C_START | I2C_STOP);
    i2c_others(p, b);
    i2c_leave(p, c, n);
}

/* SCL is high: SDA counts. */
static void i2c_risen(nh_part *p, chip *c, int n) {
    i2c *b = &c->comms.i2c[n];
    bool high = pad_seen(c, i2c_blocks[n], SIG_SDA);
    bool listens = b->clock < ACK_CLOCK ? b->kind == READ_BYTE : b->clock == ACK_CLOCK && b->kind != READ_BYTE;
    if (listens) {
        b->shift = b->clock < ACK_CLOCK ? (uint8_t)(b->shift << 1 | high) : b->shift;
        b->nack = high;
    } else if (!b->sda_low && !high) {
        i2c_lost(p, c, n);
        return;
    }
    i2c_goes_on(c, n, I2C_HIGH, b->clock == RESTART_CLOCK ? i2c_low(c, n) : i2c_high(c, n));
}

static void i2c_release(nh_part *p, chip *c, int n) {
    i2c_goes_on(c, n, I2C_RISES, NEVER);
    i2c_drive(p, c, n, false, c->comms.i2c[n].sda_low);
    if (pad_seen(c, i2c_blocks[n], SIG_SCL)) /* no pin has it */
        i2c_risen(p, c, n);
}

static void i2c_byte_over(i2c *b) {
    b->clock = 0;
    if (b->kind == ADDRESS_BYTE) {
        b->cr2 &= ~I2C_START;
        b->kind = b->reads ? READ_BYTE : WRITTEN_BYTE;
    } else {
        b->left--;
    }
    if (b->kind != READ_BYTE || b->left == b->asked)
        b->refused = b->nack;
    if (b->refused)
        b->flags |= I2C_NACKF;
}

static void i2c_due(nh_part *p, chip *c, int n) {
    i2c *b = &c->comms.i2c[n];
    switch (b->phase) {
    case I2C_IDLE:
        i2c_try_start(p, c, n);
        break;
    case I2C_BEGINS:
        b->kind = ADDRESS_BYTE;
        b->clock = 0;
        b->refused = false;
        b->reads = b->cr2 & I2C_RD_WRN;
        b->shift = (uint8_t)((b->cr2 & 0xfe) | b->reads);
        b->left = b->asked = (uint8_t)(b->cr2 >> 16);
        i2c_falls(p, c, n);
        break;
    case I2C_HOLD:
        i2c_prepare(p, c, n);
        break;
    case I2C_SETUP:
        i2c_release(p, c, n);
        break;
    case I2C_HIGH:
        if (b->clock == STOP_CLOCK) {
            b->flags |= I2C_STOPF;
            b->cr2 &= ~I2C_STOP;
            b->free = c->now + i2c_low(c, n);
            b->busy = false;
            i2c_leave(p, c, n);
            i2c_try_start(p, c, n);
        } else if (b->clock == RESTART_CLOCK) {
            i2c_goes_on(c, n, I2C_BEGINS, i2c_high(c, n));
            i2c_drive(p, c, n, false, true);
        } else {
            if (b->clock++ == ACK_CLOCK)
                i2c_byte_over(b);
            i2c_falls(p, c, n);
        }
        break;
    default:
        break;
    }
    i2c_tell(p, c, n);
}

static void i2c_in(nh_part *p, chip *c, int n, int signal, bool high) {
    i2c *b = &c->comms.i2c[n];
    if (!(b->cr1 & I2C_PE))
        return;
    if (signal == SIG_SCL) {
        if (high && b->phase == I2C_RISES) {
            i2c_risen(p, c, n);
        } else if (!high && b->phase == I2C_HIGH && b->clock <= ACK_CLOCK) {
            /* Another controller has the shorter clock. */
            i2c_due(p, c, n);
            return;
        }
    } else if (signal == SIG_SDA && pad_seen(c, i2c_blocks[n], SIG_SCL) && !b->scl_low) {
        b->busy = !high;
        if (!high && b->phase == I2C_IDLE)
            i2c_others(p, b);
        if (high)
            b->free = c->now + i2c_low(c, n);
        if (b->phase == I2C_HIGH && b->clock <= ACK_CLOCK)
            b->flags |= I2C_BERR;
        i2c_try_start(p, c, n);
    }
    i2c_tell(p, c, n);
}

/* -------------------------------------------------------------- registers */

/* PE = 0 (RM 39.4.6): the lines go, and so do the flags. The rest of the registers stays. */
static void i2c_off(nh_part *p, chip *c, int n) {
    i2c *b = &c->comms.i2c[n];
    b->flags = 0;
    b->tx_full = b->busy = false;
    b->cr2 &= ~(I2C_START | I2C_STOP | I2C_NACK);
    i2c_leave(p, c, n);
}

static void i2c_reset(nh_part *p, chip *c, int n) {
    i2c *b = &c->comms.i2c[n];
    bool scl_low = b->scl_low, sda_low = b->sda_low, calls[2] = {b->calls[0], b->calls[1]};
    *b = (i2c){.scl_low = scl_low, .sda_low = sda_low, .calls = {calls[0], calls[1]}};
    i2c_off(p, c, n);
    i2c_tell(p, c, n);
}

static void i2c_clock(nh_part *p, chip *c, int n) {
    if (c->comms.i2c[n].phase == I2C_IDLE || (block_on(c, i2c_blocks[n]) && kernel_fs(c, i2c_blocks[n])))
        return;
    nh_fault(p, "the clock of %s is switched off while it has the bus", I2C_NAME);
    i2c_leave(p, c, n);
}

static uint32_t i2c_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    i2c *b = &c->comms.i2c[n];
    uint32_t value = 0;
    switch (reg & ~3u) {
    case I2C_CR1:
        value = b->cr1;
        break;
    case I2C_CR2:
        value = b->cr2;
        break;
    case I2C_TIMINGR:
        value = b->timingr;
        break;
    case I2C_ISR:
        value = i2c_status(b);
        break;
    case I2C_RXDR: {
        if (!(b->flags & I2C_RXNE)) {
            value = b->rxdr;
            break;
        }
        uint32_t taken = b->rxdr;
        b->flags &= ~I2C_RXNE;
        if (b->phase == I2C_ASKS)
            i2c_prepare(p, c, n);
        i2c_tell(p, c, n);
        return reg & 3 ? 0 : taken;
    }
    case I2C_TXDR:
        value = b->txdr;
        break;
    case I2C_OAR1:
    case I2C_OAR2:
        value = b->own[(reg - I2C_OAR1) >> 2];
        break;
    case I2C_TIMEOUTR:
    case I2C_ICR:
    case I2C_PECR:
        break;
    default:
        no_register(p, I2C_NAME, reg);
        return 0;
    }
    stays(p, c, NEVER);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void i2c_write_cr1(nh_part *p, chip *c, int n, uint32_t value) {
    i2c *b = &c->comms.i2c[n];
    uint32_t old = b->cr1;
    if (value & I2C_CR1_REFUSED)
        refuse(p, "I2C as a target of others, SMBus or waking up from Stop (I2C_CR1)");
    if ((old & value & I2C_PE) && ((old ^ value) & (I2C_ANFOFF | 0xf00)))
        nh_fault(p, "the filters of %s change while PE = 1 (" CITE("39.9.1", "32.9.1") ")", I2C_NAME);
    b->cr1 = value & 0xdfff & ~I2C_CR1_REFUSED;
    if (!(value & I2C_PE))
        i2c_off(p, c, n);
}

static void i2c_write_cr2(nh_part *p, chip *c, int n, uint32_t value) {
    i2c *b = &c->comms.i2c[n];
    if (value & I2C_CR2_REFUSED)
        refuse(p, "I2C with 10 bits of address or with a checksum (I2C_CR2)");
    if ((b->cr2 & I2C_START) && ((b->cr2 ^ value) & 0x00ff07ff))
        nh_fault(p, "address, direction or NBYTES of %s change while START = 1 (" CITE("39.9.2", "32.9.2") ")",
                 I2C_NAME);
    /* START, STOP and NACK are only set here, and only with PE = 1 do they mean anything. */
    uint32_t set = b->cr1 & I2C_PE ? I2C_START | I2C_STOP | I2C_NACK : 0;
    b->cr2 = (value & 0x03ff07ff) | ((b->cr2 | value) & set);
    if ((b->flags & I2C_TCR) && (value >> 16 & 0xff)) {
        b->flags &= ~I2C_TCR;
        b->left = b->asked = (uint8_t)(value >> 16);
    }
    if (b->phase == I2C_IDLE)
        b->cr2 &= ~I2C_STOP; /* there is nothing to stop */
}

static void i2c_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    i2c *b = &c->comms.i2c[n];
    uint32_t at = reg & 3;
    switch (reg & ~3u) {
    case I2C_CR1:
        i2c_write_cr1(p, c, n, merged(b->cr1, value, at, bytes));
        break;
    case I2C_CR2:
        i2c_write_cr2(p, c, n, merged(b->cr2 & ~(I2C_START | I2C_STOP | I2C_NACK), value, at, bytes));
        break;
    case I2C_TIMINGR:
        if (b->cr1 & I2C_PE)
            nh_fault(p, "%s_TIMINGR is written while PE = 1 (" CITE("39.9.5", "32.9.5") ")", I2C_NAME);
        b->timingr = merged(b->timingr, value, at, bytes) & 0xf0ffffff;
        break;
    case I2C_OAR1:
    case I2C_OAR2: {
        uint32_t which = (reg - I2C_OAR1) >> 2, *own = &b->own[which];
        value = merged(*own, value, at, bytes) & (which ? 0x87fe : 0x87ff);
        if ((*own & value & OWN_ON) && *own != value)
            nh_fault(p, "%s_OAR%u changes while its address is on (" CITE("39.9.3", "32.9.3") ")", I2C_NAME,
                     (unsigned)which + 1);
        *own = value;
        break;
    }
    case I2C_TIMEOUTR:
        if (value)
            refuse(p, "the timeouts of I2C (I2C_TIMEOUTR)");
        break;
    case I2C_ISR:
        if (value & I2C_TXE) /* RM 39.9.7: throws away what waits in TXDR */
            b->tx_full = false;
        break;
    case I2C_ICR:
        b->flags &= ~(value & (I2C_NACKF | I2C_STOPF | I2C_BERR | I2C_ARLO));
        if (value & BIT(3))
            b->cr2 &= ~I2C_START;
        break;
    case I2C_TXDR:
        if (b->tx_full)
            nh_fault(p, "%s_TXDR is written while TXE = 0 (" CITE("39.9.11", "32.9.11") ")", I2C_NAME);
        b->txdr = (uint8_t)value;
        b->tx_full = b->cr1 & I2C_PE;
        b->flags &= ~I2C_TXIS;
        break;
    case I2C_PECR:
    case I2C_RXDR:
        break;
    default:
        no_register(p, I2C_NAME, reg);
        return;
    }
    if ((b->cr1 & I2C_PE) && !kernel_fs(c, i2c_blocks[n]))
        nh_fault(p, "%s is on, but the clock that RCC_CCIPR gives it stands still", I2C_NAME);
    else if (b->phase == I2C_ASKS)
        i2c_prepare(p, c, n);
    else
        i2c_try_start(p, c, n);
    i2c_tell(p, c, n);
}

static const block_kind i2c_kind = {
    .read = i2c_read,
    .write = i2c_write,
    .reset = i2c_reset,
    .clock = i2c_clock,
    .out = i2c_out,
    .in = i2c_in,
    .idle = BIT(SIG_SCL) | BIT(SIG_SDA) | BIT(SIG_SMBA),
};
