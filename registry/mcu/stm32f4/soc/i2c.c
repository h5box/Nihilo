/* i2c.c - I2C1 to I2C3 (RM chapter 27), bit by bit at their pins, as controllers of the bus and as targets.
 *
 * The manual describes the flags. SCL is watched, not assumed: the high time counts from the moment the wire is
 * high, so a slow edge makes the bus slower. What TRISE does about that the manual does not say; it only has
 * to be large enough. Times in cycles are those of HCLK.
 *
 * Left out and refused: SMBus with its timeouts and its alert. */

enum {
    I2C_CR1 = 0x00,
    I2C_CR2 = 0x04,
    I2C_OAR1 = 0x08,
    I2C_OAR2 = 0x0c,
    I2C_DR = 0x10,
    I2C_SR1 = 0x14,
    I2C_SR2 = 0x18,
    I2C_CCR = 0x1c,
    I2C_TRISE = 0x20,
};
/* CR1 */
#define I_PE BIT(0)
#define I2C_SMBUS (BIT(1) | BIT(3) | BIT(4) | BIT(13)) /* SMBUS, SMBTYPE, ENARP, ALERT */
#define ENPEC BIT(5)
#define ENGC BIT(6)
#define NOSTRETCH BIT(7)
#define START_BIT BIT(8)
#define STOP_BIT BIT(9)
#define ACK BIT(10)
#define POS BIT(11)
#define PEC BIT(12)
#define SWRST BIT(15)
/* CR2 */
#define ITERREN BIT(8)
#define ITEVTEN BIT(9)
#define ITBUFEN BIT(10)
#define DMAEN BIT(11)
#define LAST BIT(12)
/* SR1 */
#define SB BIT(0)
#define ADDR BIT(1)
#define BTF BIT(2)
#define ADD10 BIT(3)
#define STOPF BIT(4)
#define RxNE BIT(6)
#define TxE BIT(7)
#define BERR BIT(8)
#define ARLO BIT(9)
#define AF BIT(10)
#define I2C_OVR BIT(11)
#define PECERR BIT(12)
#define I2C_ERRORS (BERR | ARLO | AF | I2C_OVR | PECERR)
/* SR2 */
#define MSL BIT(0)
#define BUSY BIT(1)
#define TRA BIT(2)
#define GENCALL BIT(4)
#define DUALF BIT(7)
/* CCR */
#define DUTY BIT(14)
#define FAST BIT(15)

/* What goes on. As master, a pulse of SCL is low, rises and is high. */
enum {
    LISTENS,  /* no transfer that concerns this chip */
    HOLDS,    /* START is out, SCL still high */
    WAITS_SW, /* master, SCL low until the program has done its part */
    IS_LOW,
    GOES_UP,
    IS_HIGH,
    S_ADDRESS, /* slave: an address comes in */
    S_TAKES,
    S_GIVES,
    S_STRETCH, /* SCL low until the program has done its part */
};
enum { FOR_BIT, FOR_START, FOR_STOP };                    /* jobs of a pulse */
enum { ADDRESS, HEADER, ADDRESS_LOW, DATA_OUT, DATA_IN }; /* stages: what the present byte is */

#define I2C_BLOCK(n) (B_I2C1 + (n))
#define I2C_NAME blocks[I2C_BLOCK(n)].name
static const uint8_t i2c_irqs[I2CS][2] = {I2C_IRQS};

/* RM 27.6.8 */
static uint64_t low_time(const chip *c, int n) {
    const i2c *b = &c->i2c[n];
    uint32_t ccr = b->ccr & 0xfff, times = !(b->ccr & FAST) ? 1 : b->ccr & DUTY ? 16 : 2;
    return (uint64_t)ccr * times * bus_cycles(c, I2C_BLOCK(n));
}

static uint64_t high_time(const chip *c, int n) {
    const i2c *b = &c->i2c[n];
    uint32_t ccr = b->ccr & 0xfff, times = (b->ccr & (FAST | DUTY)) == (FAST | DUTY) ? 9 : 1;
    return (uint64_t)ccr * times * bus_cycles(c, I2C_BLOCK(n));
}

/* Neither the manual nor the datasheet gives a hold time for SDA. The I2C specification asks for
 * 300 ns inside of a device, and FREQ is there to produce the times that it wants (RM 27.6.2). */
static uint64_t hold_time(const chip *c, int n) {
    uint64_t hold = ((c->i2c[n].cr2 & 63) * 3 / 10 + 1) * bus_cycles(c, I2C_BLOCK(n));
    return hold < low_time(c, n) ? hold : 1;
}

static nh_out i2c_out(chip *c, int n, int signal) {
    i2c *b = &c->i2c[n];
    if (!(b->cr1 & I_PE) || signal > SIG_SDA)
        return NH_Z;
    return (signal == SIG_SCL ? b->pull_scl : b->pull_sda) ? NH_LOW : NH_HIGH;
}

static void pull(nh_part *p, chip *c, int n, bool scl, bool sda) {
    i2c *b = &c->i2c[n];
    b->pull_scl = scl;
    b->pull_sda = sda;
    pad_out(p, c, I2C_BLOCK(n), SIG_SCL);
    pad_out(p, c, I2C_BLOCK(n), SIG_SDA);
}

static void i2c_tell(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    uint32_t s = b->sr1, on = b->cr2;
    bool event = s & (SB | ADDR | BTF | ADD10 | STOPF), buffer = (on & ITBUFEN) && (s & (TxE | RxNE));
    bool calls[2] = {(on & ITEVTEN) && (event || buffer), (on & ITERREN) && (s & I2C_ERRORS)};
    for (int i = 0; i < 2; i++) {
        if (calls[i] != b->calls[i])
            irq_line(p, c, i2c_irqs[n][i], calls[i]);
        b->calls[i] = calls[i];
    }
    dma_ask(p, c, REQ_I2C1_TX + n, (on & DMAEN) && (s & TxE));
    dma_ask(p, c, REQ_I2C1_RX + n, (on & DMAEN) && (s & RxNE));
}

/* RM 27.3.9: C = x^8 + x^2 + x + 1, over addresses and data */
static void add_to_pec(chip *c, int n, uint32_t byte) {
    i2c *b = &c->i2c[n];
    uint32_t crc = b->pec ^ byte;
    for (int i = 0; i < 8; i++)
        crc = crc & 0x80 ? (crc << 1 ^ 0x107) : crc << 1;
    b->pec = b->cr1 & ENPEC ? crc & 0xff : 0;
}

/* ----------------------------------------------- bytes, for both roles */

static bool sends(const chip *c, int n) {
    const i2c *b = &c->i2c[n];
    return b->state == S_GIVES || (b->state != S_TAKES && b->state != S_ADDRESS && b->stage != DATA_IN);
}

/* A received byte goes to DR if there is room, else it stays where it is. */
static void deliver(chip *c, int n) {
    i2c *b = &c->i2c[n];
    if (c->i2c[n].sr1 & RxNE) {
        b->full = true;
        return;
    }
    b->rxdr = b->shift & 0xff;
    b->sr1 |= RxNE;
}

/* Whether the byte coming in is acknowledged. With POS the bit ACK speaks of the
 * byte after the present one, RM 27.6.1. */
static bool acknowledges(chip *c, int n) {
    i2c *b = &c->i2c[n];
    bool ack = b->cr1 & ACK, now = b->cr1 & POS ? b->next_ack : ack;
    b->next_ack = ack;
    /* RM 27.6.2, LAST: the byte that ends the DMA block is refused. */
    if ((b->cr2 & (DMAEN | LAST)) == (DMAEN | LAST) && dma_left(c, REQ_I2C1_RX + n) <= 1 + ((b->sr1 & RxNE) != 0))
        return false;
    if ((b->cr1 & PEC) && (b->shift & 0xff) != b->pec)
        return false;
    return now;
}

/* The byte received was the checksum if PEC is set. */
static void check_pec(chip *c, int n) {
    i2c *b = &c->i2c[n];
    if (c->i2c[n].cr1 & PEC) {
        if ((b->shift & 0xff) != b->pec)
            b->sr1 |= PECERR;
        b->cr1 &= ~PEC;
    }
    add_to_pec(c, n, b->shift & 0xff);
}

/* The level of SDA for the bit that comes next: true to pull it low. */
static bool sda_for_bit(chip *c, int n) {
    i2c *b = &c->i2c[n];
    if (b->bit < 8)
        return sends(c, n) && !(b->shift >> (7 - b->bit) & 1);
    return !sends(c, n) && acknowledges(c, n);
}

/* SCL has risen: a bit is read from the wire. */
static void sample(chip *c, int n) {
    i2c *b = &c->i2c[n];
    if (b->bit < 8 && !sends(c, n))
        b->shift = b->shift << 1 | b->sda;
    if (b->bit == 8 && sends(c, n))
        b->answered = !b->sda;
    b->bit++;
}

/* ----------------------------------------------------------------- master */

static void pulse(nh_part *p, chip *c, int n, int job) {
    i2c *b = &c->i2c[n];
    b->state = IS_LOW;
    b->job = (uint8_t)job;
    b->placed = false;
    b->since = c->cycle;
    pull(p, c, n, true, b->pull_sda);
    wait_cycle(c, WAIT_I2C1 + n, c->cycle + hold_time(c, n));
}

static void begin_byte(nh_part *p, chip *c, int n, int stage) {
    i2c *b = &c->i2c[n];
    b->stage = (uint8_t)stage;
    b->bit = 0;
    b->loaded = false;
    if (sends(c, n))
        add_to_pec(c, n, b->shift & 0xff);
    pulse(p, c, n, FOR_BIT);
}

/* The next byte to send, if there is one. */
static bool fetch(chip *c, int n) {
    i2c *b = &c->i2c[n];
    if (!(c->i2c[n].sr1 & TxE)) {
        b->shift = b->txdr;
        b->sr1 |= TxE;
    } else if (b->cr1 & PEC) {
        b->shift = b->pec;
        b->cr1 &= ~PEC;
    } else {
        return false;
    }
    b->sr1 &= ~BTF;
    return true;
}

static void end_transfer(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    bool receives = !(b->sr2 & TRA) && !(b->sr1 & SB);
    if (receives && !b->refused)
        nh_fault(p,
                 "%s ends a reception whose last byte it has acknowledged; the target goes on and may hold SDA "
                 "(RM " SECTION("27.3.3", "24.3.3") ")",
                 I2C_NAME);
    pulse(p, c, n, b->cr1 & START_BIT ? FOR_START : FOR_STOP);
}

/* The master holds SCL low between bytes. Goes on if nothing is left for the
 * program to do. */
static void master_next(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    if (b->state != WAITS_SW || (b->sr1 & (ADDR | ADD10)))
        return;
    if (b->loaded)
        begin_byte(p, c, n, b->stage);
    else if (b->cr1 & (START_BIT | STOP_BIT))
        end_transfer(p, c, n);
    else if (!(b->sr2 & TRA) && b->full)
        b->sr1 |= BTF;
    else if ((b->sr1 & SB) || b->refused)
        return; /* only START or STOP go on from here, RM 27.3.3 and 27.3.4 */
    else if (!(b->sr2 & TRA))
        begin_byte(p, c, n, DATA_IN);
    else if (fetch(c, n))
        begin_byte(p, c, n, DATA_OUT);
    else if (b->stage == DATA_OUT)
        b->sr1 |= BTF;
}

/* All 9 bits are through and SCL has been pulled low. */
static void master_byte_over(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    uint32_t stage = b->stage;
    b->state = WAITS_SW;
    wait_cycle(c, WAIT_I2C1 + n, NEVER);
    b->refused = stage == DATA_IN ? !b->pull_sda : !b->answered;
    if (stage == DATA_IN) {
        check_pec(c, n);
        deliver(c, n);
    } else if (b->refused) {
        b->sr1 |= AF;
    } else if (stage == HEADER && !(b->shift & 1)) {
        b->sr1 |= ADD10;
    } else if (stage != DATA_OUT) {
        bool reads = stage != ADDRESS_LOW && (b->shift & 1);
        b->sr1 |= ADDR | (reads ? 0 : TxE);
        /* With POS the first byte goes by what ACK is now. RM 27.3.3 sets ACK low before ADDR goes and
         * receives two bytes; hal_i2c.c does it behind that. */
        b->next_ack = b->cr1 & ACK;
        b->sr2 = (b->sr2 & ~TRA) | (reads ? 0 : TRA);
    }
    master_next(p, c, n);
}

/* What a START needs: open drain at both pins, and times that fit the clock of the bus. */
static void i2c_check(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    for (int signal = SIG_SCL; signal <= SIG_SDA; signal++) {
        int pad = c->pads_of[I2C_BLOCK(n)][signal][0] - 1;
        if (pad < 0 || !(c->port[pad >> 4].otyper & BIT(pad & 15)))
            nh_fault(p,
                     "%s sends a START, but not both of its pins are its open-drain outputs (RM " SECTION("8.3.7",
                                                                                                          "8.1.11") ")",
                     I2C_NAME);
    }
    double mhz = hertz_of(c->rcc.hclk) / bus_cycles(c, I2C_BLOCK(n)) / 1e6;
    uint32_t set = b->cr2 & 63, ccr = b->ccr, least = ccr & FAST ? set * 3 / 10 + 1 : set + 1;
    if (set < 0.95 * mhz - 0.5 || set > 1.05 * mhz + 0.5)
        nh_fault(p, "FREQ in %s_CR2 is %u, but PCLK1 is %.1f MHz (RM " SECTION("27.6.2", "24.6.2") ")", I2C_NAME,
                 (unsigned)set, mhz);
    if ((ccr & 0xfff) < ((ccr & (FAST | DUTY)) == (FAST | DUTY) ? 1 : 4))
        nh_fault(p, "CCR in %s_CCR is %u, which is too small (RM " SECTION("27.6.8", "24.6.8") ")", I2C_NAME,
                 (unsigned)(ccr & 0xfff));
    else if (mhz * 1e3 * bus_cycles(c, I2C_BLOCK(n)) / (double)(low_time(c, n) + high_time(c, n)) >
             (ccr & FAST ? 408 : 102))
        nh_fault(p, "%s makes more than %d kHz (RM " SECTION("27.3", "24.3") ")", I2C_NAME, ccr & FAST ? 400 : 100);
    if (b->trise < least)
        nh_fault(p,
                 "%s_TRISE is %u, but a rising edge may last %u periods of PCLK1 (RM " SECTION("27.6.9", "24.6.9") ")",
                 I2C_NAME, (unsigned)b->trise, (unsigned)least);
}

static void send_start(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    i2c_check(p, c, n);
    b->state = HOLDS;
    b->refused = b->full = false;
    b->pec = 0;
    b->cr1 &= ~START_BIT;
    b->sr1 = (b->sr1 & ~(TxE | BTF)) | SB;
    b->sr2 = (b->sr2 & ~TRA) | MSL | BUSY;
    pull(p, c, n, false, true);
    wait_cycle(c, WAIT_I2C1 + n, c->cycle + high_time(c, n));
}

/* A START that waits for the bus to be free. */
static void start_if_free(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    if ((b->cr1 & (I_PE | START_BIT)) != (I_PE | START_BIT) || b->state != LISTENS || (b->sr2 & BUSY))
        return;
    if (c->cycle < b->free_at)
        wait_cycle(c, WAIT_I2C1 + n, b->free_at);
    else
        send_start(p, c, n);
}

/* Lets go of the bus and forgets the transfer; flags of DR stay. */
static void leave_bus(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    b->state = LISTENS;
    b->loaded = b->refused = b->late = false;
    b->sr2 &= BUSY;
    wait_cycle(c, WAIT_I2C1 + n, NEVER);
    pull(p, c, n, false, false);
}

static void pulse_over(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    if (c->i2c[n].job == FOR_START) {
        send_start(p, c, n);
    } else if (b->job == FOR_STOP) {
        b->cr1 &= ~STOP_BIT;
        b->sr1 &= ~(TxE | BTF | SB);
        leave_bus(p, c, n);
    } else if (b->bit < 9) {
        pulse(p, c, n, FOR_BIT);
    } else {
        pull(p, c, n, true, b->pull_sda);
        master_byte_over(p, c, n);
    }
}

static void master_due(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    switch (c->i2c[n].state) {
    case HOLDS:
        b->state = WAITS_SW;
        pull(p, c, n, true, true);
        master_next(p, c, n);
        break;
    case IS_LOW:
        if (!b->placed) {
            b->placed = true;
            pull(p, c, n, true, b->job == FOR_BIT ? sda_for_bit(c, n) : b->job == FOR_STOP);
            wait_cycle(c, WAIT_I2C1 + n, b->since + low_time(c, n));
        } else {
            b->state = GOES_UP;
            pull(p, c, n, false, b->pull_sda);
        }
        break;
    case IS_HIGH:
        pulse_over(p, c, n);
        break;
    }
}

static void master_rise(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    b->state = IS_HIGH;
    wait_cycle(c, WAIT_I2C1 + n, c->cycle + 1 + high_time(c, n)); /* the next clock edge sees it */
    if (b->job != FOR_BIT)
        return;
    /* RM 27.3.4: another master pulls low what this one has let go. */
    if (sends(c, n) && b->bit < 8 && !b->pull_sda && !b->sda) {
        b->sr1 |= ARLO;
        leave_bus(p, c, n);
        return;
    }
    sample(c, n);
}

/* ------------------------------------------------------------------ slave */

static void slave_listen(chip *c, int n) {
    i2c *b = &c->i2c[n];
    b->state = S_ADDRESS;
    b->stage = ADDRESS;
    b->bit = 0;
    b->shift = 0;
    b->pec = 0;
}

/* Whether an address that has come in is one of this chip. */
static bool slave_matches(chip *c, int n) {
    i2c *b = &c->i2c[n];
    uint32_t byte = b->shift & 0xff, one = b->oar1;
    if (one & BIT(15)) {
        uint32_t header = 0xf0 | (one >> 7 & 6);
        if (b->stage == ADDRESS_LOW)
            return byte == (one & 0xff);
        return (byte & 0xfe) == header && (!(byte & 1) || b->selected);
    }
    if (byte == 0 && (b->cr1 & ENGC)) {
        b->sr2 |= GENCALL;
        return true;
    }
    if ((b->oar2 & 1) && ((byte ^ b->oar2) & 0xfe) == 0) {
        b->sr2 |= DUALF;
        return true;
    }
    return ((byte ^ one) & 0xfe) == 0;
}

/* Puts SDA to its level for the next bit once SCL has been low long enough. */
static void slave_place(chip *c, int n) {
    wait_cycle(c, WAIT_I2C1 + n, c->cycle + hold_time(c, n));
}

/* The slave holds SCL low or could. Goes on if the program has done its part. */
static void slave_next(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    if (b->state != S_STRETCH || (b->sr1 & ADDR))
        return;
    if (b->sr2 & TRA) {
        if (!fetch(c, n)) {
            b->sr1 |= b->stage == DATA_OUT ? BTF : 0;
            return;
        }
        b->stage = DATA_OUT;
        b->state = S_GIVES;
        add_to_pec(c, n, b->shift);
    } else {
        if (b->full) {
            b->sr1 |= BTF;
            return;
        }
        b->stage = DATA_IN;
        b->state = S_TAKES;
        b->shift = 0;
    }
    (void)p;
    b->bit = 0;
    slave_place(c, n);
}

/* SCL rises for a slave. */
static void slave_rise(chip *c, int n) {
    i2c *b = &c->i2c[n];
    if (b->late)
        b->sr1 |= I2C_OVR;
    b->late = false;
    sample(c, n);
}

/* The address byte is through, acknowledged by this chip. */
static void slave_addressed(chip *c, int n) {
    i2c *b = &c->i2c[n];
    uint32_t byte = b->shift & 0xff;
    add_to_pec(c, n, byte);
    if ((b->oar1 & BIT(15)) && b->stage == ADDRESS && !(byte & 1)) {
        b->stage = ADDRESS_LOW;
        b->bit = 0;
        b->shift = 0;
        slave_place(c, n);
        return;
    }
    bool gives = b->stage == ADDRESS && (byte & 1);
    b->selected = b->stage == ADDRESS_LOW;
    b->sr1 |= ADDR | (gives ? TxE : 0);
    b->sr2 = (b->sr2 & ~TRA) | (gives ? TRA : 0);
    b->state = S_STRETCH;
}

/* RM 27.3.4: without stretching the bus does not wait for the program. A byte to send may come
 * until the first pulse for it, else the last one goes out once more. */
static void slave_hurries(chip *c, int n) {
    i2c *b = &c->i2c[n];
    if (b->state != S_STRETCH || !(b->cr1 & NOSTRETCH))
        return;
    bool gives = b->sr2 & TRA;
    if (!gives && b->full) {
        b->sr1 |= I2C_OVR;
        b->full = false;
    }
    b->late = gives && !fetch(c, n);
    b->stage = gives ? DATA_OUT : DATA_IN;
    b->state = gives ? S_GIVES : S_TAKES;
    b->bit = 0;
    slave_place(c, n);
}

/* SCL has fallen after a whole byte with its acknowledge. */
static void slave_byte_over(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    if (c->i2c[n].state == S_ADDRESS) {
        slave_addressed(c, n);
    } else if (b->state == S_TAKES) {
        check_pec(c, n);
        deliver(c, n);
        b->state = S_STRETCH;
    } else if (b->answered) {
        b->state = S_STRETCH;
    } else {
        b->sr1 |= AF;
        leave_bus(p, c, n);
        return;
    }
    slave_next(p, c, n);
    slave_hurries(c, n);
    pull(p, c, n, b->state == S_STRETCH, false);
}

static void slave_fall(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    if (c->i2c[n].bit == 9) {
        slave_byte_over(p, c, n);
    } else if (b->bit == 8 && b->state == S_ADDRESS && !(slave_matches(c, n) && (b->cr1 & ACK))) {
        leave_bus(p, c, n);
    } else {
        slave_place(c, n);
    }
}

static bool is_slave(const chip *c, int n) {
    return c->i2c[n].state >= S_ADDRESS;
}

/* SDA takes its level, and SCL is let go if it had been held. */
static void slave_due(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    bool low = b->state == S_ADDRESS ? b->bit == 8 : sda_for_bit(c, n);
    pull(p, c, n, false, low);
}

/* ------------------------------------------------------------- both wires */

static void i2c_due(nh_part *p, chip *c, int n) {
    if (is_slave(c, n))
        slave_due(p, c, n);
    else if (c->i2c[n].state == LISTENS)
        start_if_free(p, c, n);
    else
        master_due(p, c, n);
    i2c_tell(p, c, n);
}

/* SDA has moved while SCL was high: START or STOP. The controller's own ones
 * have changed the state before. */
static void bus_condition(nh_part *p, chip *c, int n, bool stop) {
    i2c *b = &c->i2c[n];
    uint32_t state = b->state;
    if (!(b->cr1 & I_PE) || state == HOLDS)
        return;
    bool in_byte = is_slave(c, n) && b->bit > 0 && b->bit < 9 && !(b->bit == 1 && state != S_ADDRESS);
    if (state == IS_HIGH || (in_byte && state != S_STRETCH)) {
        b->sr1 |= BERR; /* RM 27.3.4 */
        if (!is_slave(c, n))
            return;
    }
    bool addressed = is_slave(c, n) && (b->stage != ADDRESS || state == S_STRETCH);
    leave_bus(p, c, n);
    if (!stop) {
        slave_listen(c, n);
        return;
    }
    if (addressed && !(b->sr1 & AF))
        b->sr1 |= STOPF;
    b->selected = false;
    b->free_at = c->cycle + low_time(c, n);
    start_if_free(p, c, n);
}

static void i2c_lines(nh_part *p, chip *c, int n, bool scl, bool sda) {
    i2c *b = &c->i2c[n];
    bool was_scl = b->scl, was_sda = b->sda;
    if (scl == was_scl && sda == was_sda)
        return;
    b->scl = scl;
    b->sda = sda;
    if (!scl || !sda)
        b->sr2 |= BUSY;
    if (sda != was_sda && scl && was_scl) {
        if (sda)
            b->sr2 &= ~BUSY;
        bus_condition(p, c, n, sda);
    } else if (scl != was_scl && scl) {
        if (b->state == GOES_UP)
            master_rise(p, c, n);
        else if (is_slave(c, n) && b->state != S_STRETCH)
            slave_rise(c, n);
    } else if (scl != was_scl) {
        if (b->state == IS_HIGH)
            pulse_over(p, c, n); /* another master has the shorter high time */
        else if (is_slave(c, n))
            slave_fall(p, c, n);
    }
    i2c_tell(p, c, n);
}

/* -------------------------------------------------------------- registers */

static void i2c_reset(nh_part *p, chip *c, int n) {
    bool scl = pad_seen(c, I2C_BLOCK(n), SIG_SCL), sda = pad_seen(c, I2C_BLOCK(n), SIG_SDA);
    c->i2c[n] = (i2c){.scl = scl, .sda = sda, .trise = 2, .calls = {c->i2c[n].calls[0], c->i2c[n].calls[1]}};
    c->i2c[n].sr2 = scl && sda ? 0 : BUSY;
    leave_bus(p, c, n);
    i2c_tell(p, c, n);
}

static void i2c_clock(nh_part *p, chip *c, int n) {
    if (block_on(c, I2C_BLOCK(n)) || c->i2c[n].state == LISTENS)
        return;
    nh_fault(p, "the clock of %s is switched off in the middle of a transfer", I2C_NAME);
    leave_bus(p, c, n);
}

static void i2c_in(nh_part *p, chip *c, int n, int signal, bool high) {
    i2c *b = &c->i2c[n];
    if (signal > SIG_SDA)
        return;
    i2c_lines(p, c, n, signal == SIG_SCL ? high : b->scl, signal == SIG_SDA ? high : b->sda);
}

static uint32_t read_sr1(chip *c, int n) {
    i2c *b = &c->i2c[n];
    b->read_flags = b->sr1;
    return b->sr1;
}

/* RM 27.6.7: ADDR goes by a read of SR1 and then of SR2. */
static uint32_t read_sr2(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    uint32_t value = b->sr2 | (b->pec << 8);
    if (b->read_flags & b->sr1 & ADDR) {
        b->sr1 &= ~ADDR;
        b->read_flags &= ~ADDR;
        b->stage = b->stage == DATA_OUT ? ADDRESS : b->stage;
        master_next(p, c, n);
        slave_next(p, c, n);
    }
    return value;
}

static uint32_t read_dr(nh_part *p, chip *c, int n) {
    i2c *b = &c->i2c[n];
    uint32_t value = b->rxdr;
    b->sr1 &= ~(RxNE | BTF);
    if (b->full) {
        b->full = false;
        deliver(c, n);
    }
    master_next(p, c, n);
    slave_next(p, c, n);
    return value;
}

static uint32_t i2c_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    i2c *b = &c->i2c[n];
    uint32_t value = 0;
    if ((reg & ~3u) != I2C_DR && !((reg & ~3u) == I2C_SR2 && (b->read_flags & b->sr1 & ADDR)))
        stays(p, c, NEVER);
    switch (reg & ~3u) {
    case I2C_CR1:
        value = b->cr1;
        break;
    case I2C_CR2:
        value = b->cr2;
        break;
    case I2C_OAR1:
        value = b->oar1;
        break;
    case I2C_OAR2:
        value = b->oar2;
        break;
    case I2C_DR:
        value = read_dr(p, c, n);
        break;
    case I2C_SR1:
        value = read_sr1(c, n);
        break;
    case I2C_SR2:
        value = read_sr2(p, c, n);
        break;
    case I2C_CCR:
        value = b->ccr;
        break;
    case I2C_TRISE:
        value = b->trise;
        break;
    default:
        no_register(p, I2C_NAME, reg);
    }
    i2c_tell(p, c, n);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

/* DR takes the address after SB and the second part of one after ADD10;
 * RM 27.3.3 asks for a read of SR1 before. */
static void write_dr(nh_part *p, chip *c, int n, uint32_t value) {
    i2c *b = &c->i2c[n];
    uint32_t waits = b->sr1 & (SB | ADD10);
    if (!waits) {
        b->txdr = value & 0xff;
        b->sr1 &= ~(TxE | BTF);
    } else if (!(b->read_flags & waits)) {
        nh_fault(p,
                 "an address is written to %s_DR, but %s_SR1 was not read before (RM " SECTION("27.3.3", "24.3.3") ")",
                 I2C_NAME, I2C_NAME);
        return;
    } else {
        b->shift = value & 0xff;
        b->stage = waits & ADD10 ? ADDRESS_LOW : (value & 0xf8) == 0xf0 ? HEADER : ADDRESS;
        b->loaded = true;
        b->sr1 &= ~waits;
    }
    master_next(p, c, n);
    slave_next(p, c, n);
    if (b->late && fetch(c, n)) {
        b->late = false;
        slave_place(c, n);
    }
}

static void write_i2c_cr1(nh_part *p, chip *c, int n, uint32_t value) {
    i2c *b = &c->i2c[n];
    if (value & SWRST) {
        i2c_reset(p, c, n);
        b->sr2 = 0;
        b->cr1 = SWRST;
        return;
    }
    if (value & I2C_SMBUS)
        refuse(p, "SMBus (SMBUS, SMBTYPE, ENARP and ALERT in I2C_CR1)");
    /* RM 27.6.6: STOPF goes by a read of SR1 and then a write of CR1. */
    b->sr1 &= ~(b->read_flags & STOPF);
    b->cr1 = value & 0x1fe1;
    if (!(value & I_PE)) {
        b->sr1 = 0;
        b->full = false;
        b->cr1 &= ~(START_BIT | STOP_BIT | ACK | POS | PEC);
        leave_bus(p, c, n);
    }
    pull(p, c, n, b->pull_scl, b->pull_sda);
    start_if_free(p, c, n);
    master_next(p, c, n);
}

static void i2c_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    i2c *b = &c->i2c[n];
    uint32_t at = reg & 3;
    reg &= ~3u;
    if ((b->cr1 & SWRST) && reg != I2C_CR1) {
        nh_fault(p, "%s is used while SWRST holds it in reset", I2C_NAME);
        return;
    }
    switch (reg) {
    case I2C_CR1:
        write_i2c_cr1(p, c, n, merged(b->cr1, value, at, bytes) & 0xffff);
        break;
    case I2C_CR2:
        b->cr2 = merged(b->cr2, value, at, bytes) & 0x1f3f;
        break;
    case I2C_OAR1:
        b->oar1 = merged(b->oar1, value, at, bytes) & 0xc3ff;
        break;
    case I2C_OAR2:
        b->oar2 = merged(b->oar2, value, at, bytes) & 0xff;
        break;
    case I2C_DR:
        write_dr(p, c, n, value);
        break;
    case I2C_SR1: /* writing 0 clears the errors */
        b->sr1 &= merged(~0u, value, at, bytes) | ~I2C_ERRORS;
        master_next(p, c, n);
        break;
    case I2C_CCR:
    case I2C_TRISE:
        if (b->cr1 & I_PE) {
            nh_fault(p, "%s_CCR or %s_TRISE is written while PE = 1 (RM " SECTION("27.6.8", "24.6.8") ")", I2C_NAME,
                     I2C_NAME);
            break;
        }
        if (reg == I2C_CCR)
            b->ccr = merged(b->ccr, value, at, bytes) & 0xcfff;
        else
            b->trise = merged(b->trise, value, at, bytes) & 63;
        break;
    default:
        no_register(p, I2C_NAME, reg);
    }
    i2c_tell(p, c, n);
}

static const block_kind i2c_kind = {
    .read = i2c_read,
    .write = i2c_write,
    .reset = i2c_reset,
    .clock = i2c_clock,
    .out = i2c_out,
    .in = i2c_in,
    .idle = 1 << SIG_SCL | 1 << SIG_SDA,
};
