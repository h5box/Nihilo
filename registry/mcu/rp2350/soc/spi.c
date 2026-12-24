/* spi.c - SPI0 and SPI1, the PL022 by Arm (DS 12.3), as controllers with the frames of Motorola.
 *
 * A frame is a message, so it is received with the last edge of its clock, and for SPH = 0 half a period
 * after the edge at which its last bit is read. Left out and refused: a clock that comes from others (MS), and
 * the frames of Texas Instruments and National. */

enum {
    SSPCR0 = 0x00,
    SSPCR1 = 0x04,
    SSPDR = 0x08,
    SSPSR = 0x0c,
    SSPCPSR = 0x10,
    SSPIMSC = 0x14,
    SSPRIS = 0x18,
    SSPMIS = 0x1c,
    SSPICR = 0x20,
    SSPDMACR = 0x24,
    SSPPERIPHID0 = 0xfe0,
};
/* SSPCR0 */
#define SSP_FRF (3u << 4)
#define SSP_SPO BIT(6)
#define SSP_SPH BIT(7)
/* SSPCR1 */
#define SSP_LBM BIT(0)
#define SSP_SSE BIT(1)
#define SSP_MS BIT(2)
/* Interrupts */
#define SSP_ROR BIT(0)
#define SSP_RT BIT(1)
#define SSP_RX BIT(2)
#define SSP_TX BIT(3)

/* The signals, in the order in which four pads have them */
enum { S_RX, S_CSN, S_SCK, S_TX };
#define SPI_SIGNAL(n, which) (SIG_SPI0_RX + 4 * (n) + (which))
#define SPI_NAME blocks[B_SPI0 + n].name
enum { SPI_DEEP = 8, SPI_LEVEL = 4 };

/* What a frame consists of, DS 12.3.4.10 to 12.3.4.13 */
typedef enum { SPI_RESTS, SPI_LEADS, SPI_SHIFTS, SPI_TRAILS, SPI_PARTS } spi_phase;

/* DS 12.3.4.6.1. Half a period of the clock in femtoseconds; 0 without a clock or a divider */
static uint64_t spi_half(const chip *c, int n) {
    const spi *s = &c->spi[n];
    return block_on(c, B_SPI0 + n) ? c->clk.period[CLK_PERI] * s->cpsr * (1 + (s->cr0 >> 8)) / 2 : 0;
}
static uint32_t spi_bits(const spi *s) {
    return 1 + (s->cr0 & 15);
}

static uint32_t spi_raw(const spi *s) {
    return s->raw | (s->rx.filled >= SPI_LEVEL ? SSP_RX : 0) | (s->tx.filled <= SPI_DEEP - SPI_LEVEL ? SSP_TX : 0);
}
static void spi_tell(nh_part *p, chip *c, int n) {
    irq_line(p, c, IRQ_SPI0 + n, spi_raw(&c->spi[n]) & c->spi[n].imsc);
}

/* DS 12.3.1 says of a target only that it lets go of its data line; that the controller always drives its three is
 * how the drivers of the SDK need it. */
static wire spi_out(const chip *c, int n, int signal) {
    const spi *s = &c->spi[n];
    if (signal == S_RX)
        return (wire){0};
    return (wire){signal == S_CSN   ? s->phase == SPI_RESTS || s->phase == SPI_PARTS
                  : signal == S_SCK ? (s->cr0 & SSP_SPO) != 0
                                    : s->last_bit,
                  true};
}
static void spi_pads(nh_part *p, chip *c, int n) {
    signal_out(p, c, SPI_SIGNAL(n, S_CSN));
    signal_out(p, c, SPI_SIGNAL(n, S_SCK));
    signal_out(p, c, SPI_SIGNAL(n, S_TX));
}

/* Pins that the runtime has to know */
static void spi_wire(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    int sck = pin_with(c, SPI_SIGNAL(n, S_SCK));
    if (talk_attach(p, c, TALK_SPI0 + n, sck == NH_NOWHERE ? NH_NO_PORT : NH_SPI, sck, pin_with(c, SPI_SIGNAL(n, S_TX)),
                    pin_with(c, SPI_SIGNAL(n, S_RX))) &&
        s->on_wire) {
        s->on_wire = false; /* it goes on without anybody hearing it */
        wait_time(c, WAIT_SPI0 + n, s->ends > c->now ? s->ends : c->now);
    }
}

static void spi_waits(chip *c, int n, int halves) {
    wait_time(c, WAIT_SPI0 + n, c->now + (nh_time)halves * spi_half(c, n) / 1000);
}

static void spi_shift(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    uint32_t bits = spi_bits(s), out = fifo_take(&s->tx) & (BIT(bits) - 1);
    uint64_t bit = 2 * spi_half(c, n);
    s->phase = SPI_SHIFTS;
    s->word = (uint16_t)out;
    s->ends = c->now + bits * bit / 1000;
    s->on_wire = pin_with(c, SPI_SIGNAL(n, S_SCK)) != NH_NOWHERE;
    if (!s->on_wire) {
        wait_time(c, WAIT_SPI0 + n, s->ends);
        return;
    }
    nh_msg m = nh_spi_word(out, (int)bits, (uint32_t)((bit + 500) / 1000),
                           (uint8_t)((s->cr0 & SSP_SPO ? NH_CPOL : 0) | (s->cr0 & SSP_SPH ? NH_CPHA : 0)));
    wait_time(c, WAIT_SPI0 + n, NH_NEVER);
    nh_send(p, NH_CHIP_PORT + TALK_SPI0 + n, &m);
}

/* The next frame, if there is one. With SPH = 0 the select line is low for half a period before the data come. */
static void spi_next(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    if (!(s->cr1 & SSP_SSE) || !s->tx.filled || !spi_half(c, n)) {
        s->phase = SPI_RESTS;
        s->last_bit = false;
        wait_time(c, WAIT_SPI0 + n, NH_NEVER);
    } else if (s->cr0 & SSP_SPH) {
        spi_shift(p, c, n);
    } else {
        s->phase = SPI_LEADS;
        spi_waits(c, n, 1);
    }
}

/* DS 12.3.4.10: a period after the last bit has been read the select line goes high, and with SPH = 0 it does so also
 * between frames. ESTIMATE: for half a period; the datasheet draws that pause and gives no number. */
static void spi_received(nh_part *p, chip *c, int n, uint32_t in) {
    spi *s = &c->spi[n];
    s->on_wire = false;
    s->last_bit = s->word & 1; /* before, the line is the message's */
    in = s->cr1 & SSP_LBM ? s->word : in & (BIT(spi_bits(s)) - 1);
    if (s->rx.filled < SPI_DEEP)
        fifo_add(&s->rx, in);
    else
        s->raw |= SSP_ROR;
    /* DS 12.3.4.14: nothing for 32 bits */
    wait_time(c, WAIT_SPI0_QUIET + n, c->now + 64 * spi_half(c, n) / 1000);
    if (s->cr0 & SSP_SPH && s->tx.filled && s->cr1 & SSP_SSE) {
        spi_next(p, c, n);
    } else {
        s->phase = SPI_TRAILS;
        spi_waits(c, n, s->cr0 & SSP_SPH ? 2 : 1);
    }
}

static void spi_due(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    if (s->phase == SPI_LEADS) {
        spi_shift(p, c, n);
    } else if (s->phase == SPI_SHIFTS) {
        spi_received(p, c, n, 0); /* no pin has the clock, so nobody can answer */
    } else if (s->phase == SPI_TRAILS && !(s->cr0 & SSP_SPH) && s->tx.filled) {
        s->phase = SPI_PARTS;
        spi_waits(c, n, 1);
    } else {
        spi_next(p, c, n);
    }
    spi_pads(p, c, n);
    spi_tell(p, c, n);
}

static void spi_heard(nh_part *p, chip *c, int n, const nh_msg *m) {
    if (!c->spi[n].on_wire)
        return;
    spi_received(p, c, n, pin_with(c, SPI_SIGNAL(n, S_RX)) == NH_NOWHERE ? 0 : nh_value(m));
    spi_pads(p, c, n);
    spi_tell(p, c, n);
}

static void spi_quiet_due(nh_part *p, chip *c, int n) {
    if (c->spi[n].rx.filled)
        c->spi[n].raw |= SSP_RT;
    spi_tell(p, c, n);
}

/* -------------------------------------------------------------- registers */

static void spi_reset(nh_part *p, chip *c, int n) {
    if (c->spi[n].on_wire)
        talk_attach(p, c, TALK_SPI0 + n, NH_NO_PORT, NH_NOWHERE, NH_NOWHERE, NH_NOWHERE);
    c->spi[n] = (spi){0};
    wait_time(c, WAIT_SPI0 + n, NH_NEVER);
    wait_time(c, WAIT_SPI0_QUIET + n, NH_NEVER);
    spi_wire(p, c, n);
    spi_pads(p, c, n);
    irq_line(p, c, IRQ_SPI0 + n, false);
}

static void spi_clock(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    uint64_t half = spi_half(c, n);
    if (half == s->half_fs)
        return;
    if (s->phase != SPI_RESTS)
        nh_fault(p, "the clock of %s changes while it is sending, which spoils the word", SPI_NAME);
    s->half_fs = half;
}

static uint32_t spi_status(const spi *s) {
    return (s->tx.filled ? 0 : 1) | (s->tx.filled < SPI_DEEP ? 2 : 0) | (s->rx.filled ? 4 : 0) |
           (s->rx.filled >= SPI_DEEP ? 8 : 0) | (s->phase != SPI_RESTS || s->tx.filled ? 16 : 0);
}

static uint32_t spi_read(nh_part *p, chip *c, int n, uint32_t reg) {
    static const uint8_t names[] = {0x22, 0x10, 0x34, 0x00, 0x0d, 0xf0, 0x05, 0xb1};
    spi *s = &c->spi[n];
    uint32_t word;
    if (reg != SSPDR)
        stays(p, c, NEVER);
    switch (reg) {
    case SSPCR0:
        return s->cr0;
    case SSPCR1:
        return s->cr1;
    case SSPDR:
        if (!s->rx.filled) {
            nh_fault(p, "%s is read (SSPDR) while nothing has come (RNE = 0)", SPI_NAME);
            return 0;
        }
        word = fifo_take(&s->rx);
        if (!s->rx.filled)
            s->raw &= ~SSP_RT;
        wait_time(c, WAIT_SPI0_QUIET + n, s->rx.filled ? c->now + 64 * spi_half(c, n) / 1000 : NH_NEVER);
        spi_tell(p, c, n);
        return word;
    case SSPSR:
        return spi_status(s);
    case SSPCPSR:
        return s->cpsr;
    case SSPIMSC:
        return s->imsc;
    case SSPRIS:
        return spi_raw(s);
    case SSPMIS:
        return spi_raw(s) & s->imsc;
    case SSPICR:
        return 0;
    case SSPDMACR:
        return s->dma;
    }
    if (reg >= SSPPERIPHID0)
        return names[(reg - SSPPERIPHID0) / 4];
    return no_register(p, SPI_NAME, reg);
}

static void spi_control(nh_part *p, chip *c, int n, uint32_t value) {
    spi *s = &c->spi[n];
    value &= 15;
    if (value & SSP_MS) {
        refuse(p, "SPI that is clocked by others (MS in SSPCR1)");
        value &= ~SSP_MS;
    }
    if (value & ~s->cr1 & SSP_SSE) {
        if (!s->cpsr)
            nh_fault(p, "%s is switched on with SSPCPSR = 0: 2 to 254 are allowed (DS 12.3.4.6.1)", SPI_NAME);
        if (spi_bits(s) < 4)
            nh_fault(p, "%s is switched on with words of %u bits (DSS in SSPCR0): 4 to 16 are allowed", SPI_NAME,
                     (unsigned)spi_bits(s));
    }
    s->cr1 = value;
}

static void spi_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    spi *s = &c->spi[n];
    switch (reg) {
    case SSPCR0:
    case SSPCPSR:
        if (s->phase != SPI_RESTS)
            nh_fault(p, "%s of %s is written while a word is on its way", reg == SSPCR0 ? "SSPCR0" : "SSPCPSR",
                     SPI_NAME);
        if (reg == SSPCPSR) {
            s->cpsr = put(s->cpsr, value, how) & 0xfe;
        } else {
            value = put(s->cr0, value, how) & 0xffff;
            if (value & SSP_FRF)
                refuse(p, "the frames of Texas Instruments and National in SPI (FRF in SSPCR0)");
            s->cr0 = value & ~SSP_FRF;
        }
        s->half_fs = spi_half(c, n);
        break;
    case SSPCR1:
        spi_control(p, c, n, put(s->cr1, value, how));
        break;
    case SSPDR:
        if (s->tx.filled >= SPI_DEEP) {
            nh_fault(p, "%s gets a word (SSPDR) while there is no room (TNF = 0): it is lost", SPI_NAME);
            return;
        }
        fifo_add(&s->tx, value);
        break;
    case SSPIMSC:
        s->imsc = put(s->imsc, value, how) & 15;
        break;
    case SSPICR:
        s->raw &= ~value;
        break;
    case SSPDMACR:
        s->dma = put(s->dma, value, how) & 3;
        return;
    case SSPSR:
    case SSPRIS:
    case SSPMIS:
        return;
    default:
        spi_read(p, c, n, reg);
        return;
    }
    if (s->phase == SPI_RESTS || (s->phase == SPI_TRAILS && s->cr0 & SSP_SPH && s->tx.filled))
        spi_next(p, c, n);
    spi_pads(p, c, n);
    spi_tell(p, c, n);
}

static const block_kind spi_kind = {.read = spi_read, .write = spi_write, .reset = spi_reset, .clock = spi_clock};
