/* i2c.c - I2C1 (RM chapter 13), bit by bit on the wires, as master and as slave.
 *
 * The manual describes the flags, which are those of the I2C block of the STM32F1; for what
 * it leaves open the behaviour of that block is taken. SCL is watched, not assumed: the
 * high time counts from the moment the wire is high. */

enum {
    I2C_CTLR1 = 0x00,
    I2C_CTLR2 = 0x04,
    I2C_OADDR1 = 0x08,
    I2C_OADDR2 = 0x0c,
    I2C_DATAR = 0x10,
    I2C_STAR1 = 0x14,
    I2C_STAR2 = 0x18,
    I2C_CKCFGR = 0x1c,
};
/* CTLR1 */
#define I_PE BIT(0)
#define ENPEC BIT(5)
#define ENGC BIT(6)
#define NOSTRETCH BIT(7)
#define START_BIT BIT(8)
#define STOP_BIT BIT(9)
#define ACK BIT(10)
#define POS BIT(11)
#define PEC BIT(12)
#define SWRST BIT(15)
/* CTLR2 */
#define ITERREN BIT(8)
#define ITEVTEN BIT(9)
#define ITBUFEN BIT(10)
#define DMAEN BIT(11)
#define LAST BIT(12)
/* STAR1 */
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
#define OVR BIT(11)
#define PECERR BIT(12)
#define I2C_ERRORS (BERR | ARLO | AF | OVR | PECERR)
/* STAR2 */
#define MSL BIT(0)
#define BUSY BIT(1)
#define TRA BIT(2)
#define GENCALL BIT(4)
#define DUALF BIT(7)
/* CKCFGR */
#define DUTY BIT(14)
#define FAST BIT(15)

/* What goes on. As master, a pulse of SCL is low, rises and is high. */
enum {
    LISTENS,  /* no transfer that concerns this chip */
    HOLDS,    /* START is out, SCL still high */
    WAITS_SW, /* master, SCL low until the program has done its part */
    IS_LOW,
    RISES,
    IS_HIGH,
    S_ADDRESS, /* slave: an address comes in */
    S_TAKES,
    S_GIVES,
    S_STRETCH, /* SCL low until the program has done its part */
};
enum { FOR_BIT, FOR_START, FOR_STOP };                    /* jobs of a pulse */
enum { ADDRESS, HEADER, ADDRESS_LOW, DATA_OUT, DATA_IN }; /* stages: what the present byte is */

static void i2c_init(chip *c) {
    c->i2c.scl = c->i2c.sda = true;
}

/* RM 13.11.8; that high and low times are these multiples of CCR is how WCH's
 * own library computes CCR. */
static uint64_t low_time(const chip *c) {
    uint32_t ccr = c->i2c.ckcfgr & 0xfff;
    return (uint64_t)ccr * (!(c->i2c.ckcfgr & FAST) ? 1 : c->i2c.ckcfgr & DUTY ? 16 : 2);
}

static uint64_t high_time(const chip *c) {
    uint32_t ccr = c->i2c.ckcfgr & 0xfff;
    return (uint64_t)ccr * ((c->i2c.ckcfgr & (FAST | DUTY)) == (FAST | DUTY) ? 9 : 1);
}

/* The manual gives no hold time for SDA. The I2C specification asks for 300 ns
 * inside of a device, and FREQ is there "to produce the correct timing". */
static uint64_t hold_time(const chip *c) {
    uint64_t hold = (c->i2c.ctlr2 & 63) * 3 / 10 + 1;
    return hold < low_time(c) ? hold : 1;
}

static nh_out i2c_out(const chip *c, bool scl) {
    if (!(c->i2c.ctlr1 & I_PE))
        return NH_Z;
    return (scl ? c->i2c.pull_scl : c->i2c.pull_sda) ? NH_LOW : NH_HIGH;
}

static void pull(nh_part *p, chip *c, bool scl, bool sda) {
    c->i2c.pull_scl = scl;
    c->i2c.pull_sda = sda;
    pad_refresh(p, c, i2c_map(c)[I2C_SCL]);
    pad_refresh(p, c, i2c_map(c)[I2C_SDA]);
}

static void i2c_irqs(chip *c) {
    uint32_t s = c->i2c.star1, two = c->i2c.ctlr2;
    bool event = s & (SB | ADDR | BTF | ADD10 | STOPF), buffer = (two & ITBUFEN) && (s & (TxE | RxNE));
    irq_line(c, IRQ_I2C_EVENT, (two & ITEVTEN) && (event || buffer));
    irq_line(c, IRQ_I2C_ERROR, (two & ITERREN) && (s & I2C_ERRORS));
    if (two & DMAEN)
        dma_look(c);
}

/* RM 13.10: C = x^8 + x^2 + x + 1, over addresses and data */
static void add_to_pec(chip *c, uint32_t byte) {
    uint32_t crc = c->i2c.pec ^ byte;
    for (int i = 0; i < 8; i++)
        crc = crc & 0x80 ? (crc << 1 ^ 0x107) : crc << 1;
    c->i2c.pec = c->i2c.ctlr1 & ENPEC ? crc & 0xff : 0;
}

/* ----------------------------------------------- bytes, for both roles */

static bool sends(const chip *c) {
    return c->i2c.state == S_GIVES || (c->i2c.state != S_TAKES && c->i2c.state != S_ADDRESS && c->i2c.stage != DATA_IN);
}

/* A received byte goes to DATAR if there is room, else it stays where it is. */
static void deliver(chip *c) {
    if (c->i2c.star1 & RxNE) {
        c->i2c.full = true;
        return;
    }
    c->i2c.rxdr = c->i2c.shift & 0xff;
    c->i2c.star1 |= RxNE;
}

/* Whether the byte coming in is acknowledged. With POS the bit ACK speaks of the
 * byte after the present one, RM 13.11.1. */
static bool acknowledges(chip *c) {
    bool ack = c->i2c.ctlr1 & ACK, now = c->i2c.ctlr1 & POS ? c->i2c.next_ack : ack;
    c->i2c.next_ack = ack;
    /* RM 13.11.2, LAST: the byte that ends the DMA block is refused. */
    if ((c->i2c.ctlr2 & (DMAEN | LAST)) == (DMAEN | LAST) && dma_left(c, 6) <= 1 + ((c->i2c.star1 & RxNE) != 0))
        return false;
    if ((c->i2c.ctlr1 & PEC) && (c->i2c.shift & 0xff) != c->i2c.pec)
        return false;
    return now;
}

/* The byte received was the checksum if PEC is set. */
static void check_pec(chip *c) {
    if (c->i2c.ctlr1 & PEC) {
        if ((c->i2c.shift & 0xff) != c->i2c.pec)
            c->i2c.star1 |= PECERR;
        c->i2c.ctlr1 &= ~PEC;
    }
    add_to_pec(c, c->i2c.shift & 0xff);
}

/* The level of SDA for the bit that comes next: true to pull it low. */
static bool sda_for_bit(chip *c) {
    if (c->i2c.bit < 8)
        return sends(c) && !(c->i2c.shift >> (7 - c->i2c.bit) & 1);
    return !sends(c) && acknowledges(c);
}

/* SCL has risen: a bit is read from the wire. */
static void sample(chip *c) {
    if (c->i2c.bit < 8 && !sends(c))
        c->i2c.shift = c->i2c.shift << 1 | c->i2c.sda;
    if (c->i2c.bit == 8 && sends(c))
        c->i2c.answered = !c->i2c.sda;
    c->i2c.bit++;
}

/* ----------------------------------------------------------------- master */

static void pulse(nh_part *p, chip *c, int job) {
    c->i2c.state = IS_LOW;
    c->i2c.job = (uint8_t)job;
    c->i2c.placed = false;
    c->i2c.since = c->cycle;
    pull(p, c, true, c->i2c.pull_sda);
    wait_for(c, WAIT_I2C, c->cycle + hold_time(c));
}

static void begin_byte(nh_part *p, chip *c, int stage) {
    c->i2c.stage = (uint8_t)stage;
    c->i2c.bit = 0;
    c->i2c.loaded = false;
    if (sends(c))
        add_to_pec(c, c->i2c.shift & 0xff);
    pulse(p, c, FOR_BIT);
}

/* The next byte to send, if there is one. */
static bool fetch(chip *c) {
    if (!(c->i2c.star1 & TxE)) {
        c->i2c.shift = c->i2c.txdr;
        c->i2c.star1 |= TxE;
    } else if (c->i2c.ctlr1 & PEC) {
        c->i2c.shift = c->i2c.pec;
        c->i2c.ctlr1 &= ~PEC;
    } else {
        return false;
    }
    c->i2c.star1 &= ~BTF;
    return true;
}

static void end_transfer(nh_part *p, chip *c) {
    bool receives = !(c->i2c.star2 & TRA) && !(c->i2c.star1 & SB);
    if (receives && !c->i2c.refused)
        nh_fault(p, "I2C1 ends a reception whose last byte it has acknowledged; the target goes on and may hold SDA "
                    "(RM 13.3)");
    pulse(p, c, c->i2c.ctlr1 & START_BIT ? FOR_START : FOR_STOP);
}

/* The master holds SCL low between bytes. Goes on if nothing is left for the
 * program to do. */
static void master_next(nh_part *p, chip *c) {
    if (c->i2c.state != WAITS_SW || (c->i2c.star1 & (ADDR | ADD10)))
        return;
    if (c->i2c.loaded)
        begin_byte(p, c, c->i2c.stage);
    else if (c->i2c.ctlr1 & (START_BIT | STOP_BIT))
        end_transfer(p, c);
    else if (!(c->i2c.star2 & TRA) && c->i2c.full)
        c->i2c.star1 |= BTF;
    else if ((c->i2c.star1 & SB) || c->i2c.refused)
        return; /* only START or STOP go on from here, RM 13.3 and 13.5.2 */
    else if (!(c->i2c.star2 & TRA))
        begin_byte(p, c, DATA_IN);
    else if (fetch(c))
        begin_byte(p, c, DATA_OUT);
    else if (c->i2c.stage == DATA_OUT)
        c->i2c.star1 |= BTF;
}

/* All 9 bits are through and SCL has been pulled low. */
static void master_byte_over(nh_part *p, chip *c) {
    uint32_t stage = c->i2c.stage;
    c->i2c.state = WAITS_SW;
    wait_for(c, WAIT_I2C, NEVER);
    c->i2c.refused = stage == DATA_IN ? !c->i2c.pull_sda : !c->i2c.answered;
    if (stage == DATA_IN) {
        check_pec(c);
        deliver(c);
    } else if (c->i2c.refused) {
        c->i2c.star1 |= AF;
    } else if (stage == HEADER && !(c->i2c.shift & 1)) {
        c->i2c.star1 |= ADD10;
    } else if (stage != DATA_OUT) {
        bool reads = stage != ADDRESS_LOW && (c->i2c.shift & 1);
        c->i2c.star1 |= ADDR | (reads ? 0 : TxE);
        c->i2c.star2 = (c->i2c.star2 & ~TRA) | (reads ? 0 : TRA);
    }
    master_next(p, c);
}

static void send_start(nh_part *p, chip *c) {
    const uint8_t *pads = i2c_map(c);
    if (pad_mode(c, pads[I2C_SCL]) < 13 || pad_mode(c, pads[I2C_SDA]) < 13)
        nh_fault(p, "I2C1 sends a START, but its pins are not open-drain outputs of the peripheral (RM table 7-5)");
    double mhz = hclk(c) / 1e6, set = c->i2c.ctlr2 & 63;
    if (set < 0.95 * mhz - 0.5 || set > 1.05 * mhz + 0.5)
        nh_fault(p, "FREQ in I2C1_CTLR2 is %.0f, but HCLK is %.1f MHz (RM 13.11.2)", set, mhz);
    if (low_time(c) < 4)
        nh_fault(p, "CCR in I2C1_CKCFGR is %u, which is too small", (unsigned)(c->i2c.ckcfgr & 0xfff));
    c->i2c.state = HOLDS;
    c->i2c.refused = c->i2c.full = false;
    c->i2c.pec = 0;
    c->i2c.ctlr1 &= ~START_BIT;
    c->i2c.star1 = (c->i2c.star1 & ~(TxE | BTF)) | SB;
    c->i2c.star2 = (c->i2c.star2 & ~TRA) | MSL | BUSY;
    pull(p, c, false, true);
    wait_for(c, WAIT_I2C, c->cycle + high_time(c));
}

/* A START that waits for the bus to be free. */
static void start_if_free(nh_part *p, chip *c) {
    if ((c->i2c.ctlr1 & (I_PE | START_BIT)) != (I_PE | START_BIT) || c->i2c.state != LISTENS || (c->i2c.star2 & BUSY))
        return;
    if (c->cycle < c->i2c.free_at)
        wait_for(c, WAIT_I2C, c->i2c.free_at);
    else
        send_start(p, c);
}

/* Lets go of the bus and forgets the transfer; flags of DATAR stay. */
static void leave_bus(nh_part *p, chip *c) {
    c->i2c.state = LISTENS;
    c->i2c.loaded = c->i2c.refused = c->i2c.late = false;
    c->i2c.star2 &= BUSY;
    wait_for(c, WAIT_I2C, NEVER);
    pull(p, c, false, false);
}

static void pulse_over(nh_part *p, chip *c) {
    if (c->i2c.job == FOR_START) {
        send_start(p, c);
    } else if (c->i2c.job == FOR_STOP) {
        c->i2c.ctlr1 &= ~STOP_BIT;
        c->i2c.star1 &= ~(TxE | BTF | SB);
        leave_bus(p, c);
    } else if (c->i2c.bit < 9) {
        pulse(p, c, FOR_BIT);
    } else {
        pull(p, c, true, c->i2c.pull_sda);
        master_byte_over(p, c);
    }
}

static void master_due(nh_part *p, chip *c) {
    switch (c->i2c.state) {
    case HOLDS:
        c->i2c.state = WAITS_SW;
        pull(p, c, true, true);
        master_next(p, c);
        break;
    case IS_LOW:
        if (!c->i2c.placed) {
            c->i2c.placed = true;
            pull(p, c, true, c->i2c.job == FOR_BIT ? sda_for_bit(c) : c->i2c.job == FOR_STOP);
            wait_for(c, WAIT_I2C, c->i2c.since + low_time(c));
        } else {
            c->i2c.state = RISES;
            pull(p, c, false, c->i2c.pull_sda);
        }
        break;
    case IS_HIGH:
        pulse_over(p, c);
        break;
    }
}

static void master_rise(nh_part *p, chip *c) {
    c->i2c.state = IS_HIGH;
    wait_for(c, WAIT_I2C, c->cycle + 1 + high_time(c)); /* the next clock edge sees it */
    if (c->i2c.job != FOR_BIT)
        return;
    /* RM 13.5.3: another master pulls low what this one has let go. */
    if (sends(c) && c->i2c.bit < 8 && !c->i2c.pull_sda && !c->i2c.sda) {
        c->i2c.star1 |= ARLO;
        leave_bus(p, c);
        return;
    }
    sample(c);
}

/* ------------------------------------------------------------------ slave */

static void slave_listen(chip *c) {
    c->i2c.state = S_ADDRESS;
    c->i2c.stage = ADDRESS;
    c->i2c.bit = 0;
    c->i2c.shift = 0;
    c->i2c.pec = 0;
}

/* Whether an address that has come in is one of this chip. */
static bool slave_matches(chip *c) {
    uint32_t byte = c->i2c.shift & 0xff, one = c->i2c.oaddr1;
    if (one & BIT(15)) {
        uint32_t header = 0xf0 | (one >> 7 & 6);
        if (c->i2c.stage == ADDRESS_LOW)
            return byte == (one & 0xff);
        return (byte & 0xfe) == header && (!(byte & 1) || c->i2c.selected);
    }
    if (byte == 0 && (c->i2c.ctlr1 & ENGC)) {
        c->i2c.star2 |= GENCALL;
        return true;
    }
    if ((c->i2c.oaddr2 & 1) && ((byte ^ c->i2c.oaddr2) & 0xfe) == 0) {
        c->i2c.star2 |= DUALF;
        return true;
    }
    return ((byte ^ one) & 0xfe) == 0;
}

/* Puts SDA to its level for the next bit once SCL has been low long enough. */
static void slave_place(chip *c) {
    wait_for(c, WAIT_I2C, c->cycle + hold_time(c));
}

/* The slave holds SCL low or could. Goes on if the program has done its part. */
static void slave_next(nh_part *p, chip *c) {
    if (c->i2c.state != S_STRETCH || (c->i2c.star1 & ADDR))
        return;
    if (c->i2c.star2 & TRA) {
        if (!fetch(c)) {
            c->i2c.star1 |= c->i2c.stage == DATA_OUT ? BTF : 0;
            return;
        }
        c->i2c.stage = DATA_OUT;
        c->i2c.state = S_GIVES;
        add_to_pec(c, c->i2c.shift);
    } else {
        if (c->i2c.full) {
            c->i2c.star1 |= BTF;
            return;
        }
        c->i2c.stage = DATA_IN;
        c->i2c.state = S_TAKES;
        c->i2c.shift = 0;
    }
    (void)p;
    c->i2c.bit = 0;
    slave_place(c);
}

/* SCL rises for a slave. */
static void slave_rise(chip *c) {
    if (c->i2c.late)
        c->i2c.star1 |= OVR;
    c->i2c.late = false;
    sample(c);
}

/* The address byte is through, acknowledged by this chip. */
static void slave_addressed(chip *c) {
    uint32_t byte = c->i2c.shift & 0xff;
    add_to_pec(c, byte);
    if ((c->i2c.oaddr1 & BIT(15)) && c->i2c.stage == ADDRESS && !(byte & 1)) {
        c->i2c.stage = ADDRESS_LOW;
        c->i2c.bit = 0;
        c->i2c.shift = 0;
        slave_place(c);
        return;
    }
    bool gives = c->i2c.stage == ADDRESS && (byte & 1);
    c->i2c.selected = c->i2c.stage == ADDRESS_LOW;
    c->i2c.star1 |= ADDR | (gives ? TxE : 0);
    c->i2c.star2 = (c->i2c.star2 & ~TRA) | (gives ? TRA : 0);
    c->i2c.state = S_STRETCH;
}

/* RM 13.5.4: without stretching the bus does not wait for the program. A byte to send may come
 * until the first pulse for it, else the last one goes out once more. */
static void slave_hurries(chip *c) {
    if (c->i2c.state != S_STRETCH || !(c->i2c.ctlr1 & NOSTRETCH))
        return;
    bool gives = c->i2c.star2 & TRA;
    if (!gives && c->i2c.full) {
        c->i2c.star1 |= OVR;
        c->i2c.full = false;
    }
    c->i2c.late = gives && !fetch(c);
    c->i2c.stage = gives ? DATA_OUT : DATA_IN;
    c->i2c.state = gives ? S_GIVES : S_TAKES;
    c->i2c.bit = 0;
    slave_place(c);
}

/* SCL has fallen after a whole byte with its acknowledge. */
static void slave_byte_over(nh_part *p, chip *c) {
    if (c->i2c.state == S_ADDRESS) {
        slave_addressed(c);
    } else if (c->i2c.state == S_TAKES) {
        check_pec(c);
        deliver(c);
        c->i2c.state = S_STRETCH;
    } else if (c->i2c.answered) {
        c->i2c.state = S_STRETCH;
    } else {
        c->i2c.star1 |= AF;
        leave_bus(p, c);
        return;
    }
    slave_next(p, c);
    slave_hurries(c);
    pull(p, c, c->i2c.state == S_STRETCH, false);
}

static void slave_fall(nh_part *p, chip *c) {
    if (c->i2c.bit == 9) {
        slave_byte_over(p, c);
    } else if (c->i2c.bit == 8 && c->i2c.state == S_ADDRESS && !(slave_matches(c) && (c->i2c.ctlr1 & ACK))) {
        leave_bus(p, c);
    } else {
        slave_place(c);
    }
}

static bool is_slave(const chip *c) {
    return c->i2c.state >= S_ADDRESS;
}

/* SDA takes its level, and SCL is let go if it had been held. */
static void slave_due(nh_part *p, chip *c) {
    bool low = c->i2c.state == S_ADDRESS ? c->i2c.bit == 8 : sda_for_bit(c);
    pull(p, c, false, low);
}

/* ------------------------------------------------------------- both wires */

static void i2c_due(nh_part *p, chip *c) {
    if (is_slave(c))
        slave_due(p, c);
    else if (c->i2c.state == LISTENS)
        start_if_free(p, c);
    else
        master_due(p, c);
    i2c_irqs(c);
}

/* SDA has moved while SCL was high: START or STOP. The controller's own ones
 * have changed the state before. */
static void bus_condition(nh_part *p, chip *c, bool stop) {
    uint32_t state = c->i2c.state;
    if (!(c->i2c.ctlr1 & I_PE) || state == HOLDS)
        return;
    bool in_byte = is_slave(c) && c->i2c.bit > 0 && c->i2c.bit < 9 && !(c->i2c.bit == 1 && state != S_ADDRESS);
    if (state == IS_HIGH || (in_byte && state != S_STRETCH)) {
        c->i2c.star1 |= BERR; /* RM 13.5.1 */
        if (!is_slave(c))
            return;
    }
    bool addressed = is_slave(c) && (c->i2c.stage != ADDRESS || state == S_STRETCH);
    leave_bus(p, c);
    if (!stop) {
        slave_listen(c);
        return;
    }
    if (addressed && !(c->i2c.star1 & AF))
        c->i2c.star1 |= STOPF;
    c->i2c.selected = false;
    c->i2c.free_at = c->cycle + low_time(c);
    start_if_free(p, c);
}

static void i2c_lines(nh_part *p, chip *c, bool scl, bool sda) {
    bool was_scl = c->i2c.scl, was_sda = c->i2c.sda;
    if ((scl == was_scl && sda == was_sda) || !(c->apb1_on & APB1_I2C))
        return;
    c->i2c.scl = scl;
    c->i2c.sda = sda;
    if (!scl || !sda)
        c->i2c.star2 |= BUSY;
    if (sda != was_sda && scl && was_scl) {
        if (sda)
            c->i2c.star2 &= ~BUSY;
        bus_condition(p, c, sda);
    } else if (scl != was_scl && scl) {
        if (c->i2c.state == RISES)
            master_rise(p, c);
        else if (is_slave(c) && c->i2c.state != S_STRETCH)
            slave_rise(c);
    } else if (scl != was_scl) {
        if (c->i2c.state == IS_HIGH)
            pulse_over(p, c); /* another master has the shorter high time */
        else if (is_slave(c))
            slave_fall(p, c);
    }
    i2c_irqs(c);
}

/* -------------------------------------------------------------- registers */

static void i2c_reset(nh_part *p, chip *c) {
    bool scl = c->i2c.scl, sda = c->i2c.sda;
    memset(&c->i2c, 0, sizeof c->i2c);
    c->i2c.scl = scl;
    c->i2c.sda = sda;
    c->i2c.star2 = scl && sda ? 0 : BUSY;
    leave_bus(p, c);
    i2c_irqs(c);
}

static void i2c_stops(nh_part *p, chip *c) {
    if (c->i2c.state != LISTENS)
        nh_fault(p, "the clock of I2C1 is switched off in the middle of a transfer");
    leave_bus(p, c);
}

static uint32_t read_star1(chip *c) {
    c->i2c.read_flags = c->i2c.star1;
    return c->i2c.star1;
}

/* RM 13.11.7: ADDR goes by a read of STAR1 and then of STAR2. */
static uint32_t read_star2(nh_part *p, chip *c) {
    uint32_t value = c->i2c.star2 | (c->i2c.pec << 8);
    if (c->i2c.read_flags & c->i2c.star1 & ADDR) {
        c->i2c.star1 &= ~ADDR;
        c->i2c.read_flags &= ~ADDR;
        c->i2c.stage = c->i2c.stage == DATA_OUT ? ADDRESS : c->i2c.stage;
        c->i2c.next_ack = c->i2c.ctlr1 & ACK; /* with POS, for the first byte */
        master_next(p, c);
        slave_next(p, c);
    }
    return value;
}

static uint32_t read_datar(nh_part *p, chip *c) {
    uint32_t value = c->i2c.rxdr;
    c->i2c.star1 &= ~(RxNE | BTF);
    if (c->i2c.full) {
        c->i2c.full = false;
        deliver(c);
    }
    master_next(p, c);
    slave_next(p, c);
    return value;
}

static uint32_t i2c_read(nh_part *p, chip *c, uint32_t reg) {
    uint32_t value = 0;
    if (reg != I2C_DATAR && !(reg == I2C_STAR2 && (c->i2c.read_flags & c->i2c.star1 & ADDR)))
        stays(p, c, NEVER);
    switch (reg) {
    case I2C_CTLR1:
        value = c->i2c.ctlr1;
        break;
    case I2C_CTLR2:
        value = c->i2c.ctlr2;
        break;
    case I2C_OADDR1:
        value = c->i2c.oaddr1;
        break;
    case I2C_OADDR2:
        value = c->i2c.oaddr2;
        break;
    case I2C_DATAR:
        value = read_datar(p, c);
        break;
    case I2C_STAR1:
        value = read_star1(c);
        break;
    case I2C_STAR2:
        value = read_star2(p, c);
        break;
    case I2C_CKCFGR:
        value = c->i2c.ckcfgr;
        break;
    default:
        no_register(p, "I2C1", reg);
    }
    i2c_irqs(c);
    return value;
}

/* DATAR takes the address after SB and the second part of one after ADD10;
 * RM 13.3 asks for a read of STAR1 before. */
static void write_datar(nh_part *p, chip *c, uint32_t value) {
    uint32_t waits = c->i2c.star1 & (SB | ADD10);
    if (!waits) {
        c->i2c.txdr = value & 0xff;
        c->i2c.star1 &= ~(TxE | BTF);
    } else if (!(c->i2c.read_flags & waits)) {
        nh_fault(p, "an address is written to I2C1_DATAR, but I2C1_STAR1 was not read before (RM 13.3)");
        return;
    } else {
        c->i2c.shift = value & 0xff;
        c->i2c.stage = waits & ADD10 ? ADDRESS_LOW : (value & 0xf8) == 0xf0 ? HEADER : ADDRESS;
        c->i2c.loaded = true;
        c->i2c.star1 &= ~waits;
    }
    master_next(p, c);
    slave_next(p, c);
    if (c->i2c.late && fetch(c)) {
        c->i2c.late = false;
        slave_place(c);
    }
}

static void write_i2c_ctlr1(nh_part *p, chip *c, uint32_t value) {
    if (value & SWRST) {
        i2c_reset(p, c);
        c->i2c.star2 = 0;
        c->i2c.ctlr1 = SWRST;
        return;
    }
    /* RM 13.11.6: STOPF goes by a read of STAR1 and then a write of CTLR1. */
    c->i2c.star1 &= ~(c->i2c.read_flags & STOPF);
    c->i2c.ctlr1 = value & 0x1fe1;
    if (!(value & I_PE)) {
        c->i2c.star1 = 0;
        c->i2c.full = false;
        c->i2c.ctlr1 &= ~(START_BIT | STOP_BIT | ACK | POS | PEC);
        leave_bus(p, c);
    }
    pull(p, c, c->i2c.pull_scl, c->i2c.pull_sda);
    start_if_free(p, c);
    master_next(p, c);
}

static void i2c_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    if ((c->i2c.ctlr1 & SWRST) && reg != I2C_CTLR1) {
        nh_fault(p, "I2C1 is used while SWRST holds it in reset");
        return;
    }
    switch (reg) {
    case I2C_CTLR1:
        write_i2c_ctlr1(p, c, value);
        break;
    case I2C_CTLR2:
        c->i2c.ctlr2 = value & 0x1f3f;
        break;
    case I2C_OADDR1:
        c->i2c.oaddr1 = value & 0x83ff;
        break;
    case I2C_OADDR2:
        c->i2c.oaddr2 = value & 0xff;
        break;
    case I2C_DATAR:
        write_datar(p, c, value);
        break;
    case I2C_STAR1: /* writing 0 clears the errors */
        c->i2c.star1 &= value | ~I2C_ERRORS;
        master_next(p, c);
        break;
    case I2C_CKCFGR:
        c->i2c.ckcfgr = value & 0xcfff;
        break;
    default:
        no_register(p, "I2C1", reg);
    }
    i2c_irqs(c);
}
