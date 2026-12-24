/* spi.c - SPI1 to SPI3 as controllers with a line in each direction (RM chapter 28): frames of 8 and 16
 * bits, one waiting in each direction, select line, mode fault.
 *
 * A frame is a message, so RXNE comes with the last edge of SCK, half a period later than the manual
 * says for CPHA = 0. Left out and refused: the other side of the bus (MSTR = 0), a single data line,
 * receiving only, CRC, TI mode, I2S. */

enum {
    SPI_CR1 = 0x00,
    SPI_CR2 = 0x04,
    SPI_SR = 0x08,
    SPI_DR = 0x0c,
    SPI_CRCPR = 0x10,
    SPI_RXCRCR = 0x14,
    SPI_TXCRCR = 0x18,
    SPI_I2SCFGR = 0x1c,
    SPI_I2SPR = 0x20,
};
/* CR1 */
#define CPHA BIT(0)
#define CPOL BIT(1)
#define MSTR BIT(2)
#define SPE BIT(6)
#define LSBFIRST BIT(7)
#define SSI BIT(8)
#define SSM BIT(9)
#define DFF BIT(11)
#define SPI_CR1_REFUSED 0xf400u /* RXONLY, CRC, BIDIMODE, BIDIOE */
/* CR2 */
#define RXDMAEN BIT(0)
#define TXDMAEN BIT(1)
#define SSOE BIT(2)
#define SPI_FRF BIT(4)
#define SPI_ERRIE BIT(5)
#define SPI_RXNEIE BIT(6)
#define SPI_TXEIE BIT(7)
/* SR */
#define SPI_RXNE BIT(0)
#define SPI_TXE BIT(1)
#define SPI_MODF BIT(5)
#define SPI_OVR BIT(6)
#define SPI_BSY BIT(7)

static const uint8_t spi_blocks[SPIS] = {B_SPI1, B_SPI2, B_SPI3};
static const uint8_t spi_irqs[SPIS] = {IRQ_SPI1, IRQ_SPI2, IRQ_SPI3};
#define SPI_NAME blocks[spi_blocks[n]].name

static uint32_t spi_bits(const spi *s) {
    return s->cr1 & DFF ? 16 : 8;
}
static bool spi_runs(const spi *s) {
    return (s->cr1 & (SPE | MSTR)) == (SPE | MSTR);
}
/* Half a period of SCK in cycles of HCLK, RM 28.5.1 */
static uint64_t spi_half(const chip *c, int n) {
    return (uint64_t)bus_cycles(c, spi_blocks[n]) << (c->spi[n].cr1 >> 3 & 7);
}

static uint32_t spi_status(const spi *s) {
    return s->flags | (s->busy || s->waits ? SPI_BSY : 0) | (s->waits ? 0 : SPI_TXE) | (s->received ? SPI_RXNE : 0);
}

static void spi_tell(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    uint32_t v = spi_status(s);
    bool on = ((s->cr2 & SPI_TXEIE) && (v & SPI_TXE)) || ((s->cr2 & SPI_RXNEIE) && (v & SPI_RXNE)) ||
              ((s->cr2 & SPI_ERRIE) && (v & (SPI_OVR | SPI_MODF)));
    dma_ask(p, c, REQ_SPI1_RX + n, (s->cr2 & RXDMAEN) && (v & SPI_RXNE));
    dma_ask(p, c, REQ_SPI1_TX + n, (s->cr2 & TXDMAEN) && (v & SPI_TXE));
    if (on == s->calls)
        return;
    s->calls = on;
    irq_line(p, c, spi_irqs[n], on);
}

static nh_out spi_out(chip *c, int n, int signal) {
    const spi *s = &c->spi[n];
    if (!spi_runs(s))
        return NH_Z;
    if (signal == SIG_SCK)
        return level_of(s->cr1 & CPOL);
    if (signal == SIG_MOSI)
        return level_of(s->mosi);
    /* RM 28.3.1: low from SPE = 1 to SPE = 0 */
    return signal == SIG_NSS && (s->cr2 & SSOE) && !(s->cr1 & SSM) ? NH_LOW : NH_Z;
}

static void spi_pads(nh_part *p, chip *c, int n) {
    pad_out(p, c, spi_blocks[n], SIG_MOSI);
    pad_out(p, c, spi_blocks[n], SIG_SCK);
    pad_out(p, c, spi_blocks[n], SIG_NSS);
}

/* A frame begins if there is one. The first edge of SCK comes half a period later: the manual gives no
 * time between writing the data and that edge. */
static void spi_begin(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    s->on_wire = false;
    s->busy = spi_runs(s) && s->waits;
    if (!s->busy) {
        wait_cycle(c, WAIT_SPI1_END + n, NEVER);
        return;
    }
    uint32_t bits = spi_bits(s), out = s->tx;
    s->waits = false;
    s->last_bit = out >> (s->cr1 & LSBFIRST ? bits - 1 : 0) & 1;
    s->ends = c->cycle + 2 * bits * spi_half(c, n);
    if (!talk_attached(c, TALK_SPI + n)) {
        wait_cycle(c, WAIT_SPI1_END + n, s->ends);
        return;
    }
    uint8_t flags =
        (uint8_t)((s->cr1 & CPOL ? NH_CPOL : 0) | (s->cr1 & CPHA ? NH_CPHA : 0) | (s->cr1 & LSBFIRST ? NH_LSB : 0));
    nh_msg m = nh_spi_word(out, (int)bits, (uint32_t)((2 * spi_half(c, n) * c->rcc.hclk + 500) / 1000), flags);
    s->on_wire = true;
    nh_send(p, NH_CHIP_PORT + TALK_SPI + n, &m);
}

/* The frame under way breaks off. */
static void spi_stop(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    if (s->on_wire)
        talk_cut(p, c, TALK_SPI + n);
    s->on_wire = s->busy = false;
    wait_cycle(c, WAIT_SPI1_END + n, NEVER);
}

/* Pins that the runtime has to know */
static void spi_wire(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    int block = spi_blocks[n], sck = pin_with(c, block, SIG_SCK);
    nh_wire kind = sck == NH_NOWHERE ? NH_NO_PORT : NH_SPI;
    if (talk_attach(p, c, TALK_SPI + n, kind, sck, pin_with(c, block, SIG_MOSI), pin_with(c, block, SIG_MISO)) &&
        s->on_wire) {
        s->on_wire = false; /* it goes on without anybody hearing it */
        wait_cycle(c, WAIT_SPI1_END + n, s->ends > c->cycle ? s->ends : c->cycle);
    }
}

/* RM 28.3.10: what comes while the one before has not been read is lost. */
static void spi_received(spi *s, uint32_t in) {
    if (s->received) {
        s->flags |= SPI_OVR;
        s->data_read = false;
        return;
    }
    s->rx = (uint16_t)in;
    s->received = true;
}

static void spi_over(nh_part *p, chip *c, int n, uint32_t in) {
    spi *s = &c->spi[n];
    s->mosi = s->last_bit;
    pad_out(p, c, spi_blocks[n], SIG_MOSI);
    spi_received(s, pad_connected(c, spi_blocks[n], SIG_MISO) ? in : 0);
    spi_begin(p, c, n);
    spi_tell(p, c, n);
}

static void spi_heard(nh_part *p, chip *c, int n, const nh_msg *m) {
    if (c->spi[n].on_wire)
        spi_over(p, c, n, nh_value(m));
}

/* No pin has SCK, so nothing can answer. */
static void spi_unheard(nh_part *p, chip *c, int n) {
    spi_over(p, c, n, 0);
}

/* RM 28.3.10: another controller has taken the bus, or so it looks. The manual does not say whether SPE
 * matters; here it does. */
static void spi_check_select(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    bool high = s->cr1 & SSM ? s->cr1 & SSI : pad_seen(c, spi_blocks[n], SIG_NSS);
    if (!spi_runs(s) || high || (!(s->cr1 & SSM) && (s->cr2 & SSOE)))
        return;
    s->flags |= SPI_MODF;
    s->status_read = false;
    s->cr1 &= ~(SPE | MSTR);
    spi_stop(p, c, n);
    spi_pads(p, c, n);
}

static void spi_in(nh_part *p, chip *c, int n, int signal, bool high) {
    if (signal != SIG_NSS)
        spi_wire(p, c, n);
    if (signal != SIG_NSS || high)
        return;
    spi_check_select(p, c, n);
    spi_tell(p, c, n);
}

/* -------------------------------------------------------------- registers */

static void spi_reset(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    bool called = s->calls;
    bool on_wire = s->on_wire;
    *s = (spi){.crcpr = 7, .calls = called, .on_wire = on_wire};
    spi_stop(p, c, n);
    spi_wire(p, c, n);
    spi_pads(p, c, n);
    spi_tell(p, c, n);
}

/* DS table 55: the fastest SCK of a controller, of SPI1 only above 2.7 V */
static void spi_check_rate(nh_part *p, const chip *c, int n) {
    double hertz = hertz_of(c->rcc.hclk) / 2 / (double)spi_half(c, n);
    double top = n == 0 && nh_volts(p, PIN_VDD) >= 2.7 ? 42e6 : 21e6;
    if (hertz > top * 1.05)
        nh_fault(p, "SCK of %s runs at %.1f MHz, but %.0f MHz is the most here (DS table 55)", SPI_NAME, hertz / 1e6,
                 top / 1e6);
}

static void spi_clock(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    if (!s->busy)
        return;
    if (!block_on(c, spi_blocks[n])) {
        nh_fault(p, "the clock of %s is switched off while it is sending", SPI_NAME);
        spi_stop(p, c, n);
    } else {
        spi_check_rate(p, c, n);
    }
}

static uint32_t spi_take(nh_part *p, chip *c, int n) {
    spi *s = &c->spi[n];
    s->data_read = true;
    if (s->received) {
        s->received = false;
        spi_tell(p, c, n);
    }
    return s->rx;
}

static uint32_t spi_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    spi *s = &c->spi[n];
    uint32_t value = 0;
    switch (reg & ~3u) {
    case SPI_DR:
        return spi_take(p, c, n) >> 8 * (reg & 3) & lanes(bytes);
    case SPI_SR:
        value = spi_status(s);
        s->status_read = true;
        if ((s->flags & SPI_OVR) && s->data_read) { /* RM 28.3.10 */
            s->flags &= ~SPI_OVR;
            spi_tell(p, c, n);
            return value >> 8 * (reg & 3) & lanes(bytes);
        }
        break;
    case SPI_CR1:
        value = s->cr1;
        break;
    case SPI_CR2:
        value = s->cr2;
        break;
    case SPI_CRCPR:
        value = s->crcpr;
        break;
    case SPI_I2SPR:
        value = 2;
        break;
    case SPI_RXCRCR:
    case SPI_TXCRCR:
    case SPI_I2SCFGR:
        break;
    default:
        no_register(p, SPI_NAME, reg);
        return 0;
    }
    stays(p, c, NEVER);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void spi_write_cr1(nh_part *p, chip *c, int n, uint32_t value) {
    spi *s = &c->spi[n];
    uint32_t old = s->cr1, changed = old ^ value;
    if (value & SPI_CR1_REFUSED)
        refuse(p, "receiving only, CRC or a single data line of SPI (SPI_CR1)");
    value &= ~SPI_CR1_REFUSED;
    if ((value & SPE) && !(value & MSTR) && !(s->flags & SPI_MODF))
        refuse(p, "SPI that is clocked by others (MSTR = 0 in SPI_CR1)");
    if (s->busy && (changed & ~(SSI | SSM)))
        nh_fault(p, "%s_CR1 changes while a frame is on its way (RM 28.5.1)", SPI_NAME);
    else if ((old & value & SPE) && (changed & (CPOL | CPHA | DFF)))
        nh_fault(p, "CPOL, CPHA or DFF of %s changes while SPE = 1 (RM 28.3.1)", SPI_NAME);
    if (s->flags & SPI_MODF) {
        value &= ~(SPE | MSTR);
        if (s->status_read)
            s->flags &= ~SPI_MODF;
    }
    s->cr1 = value;
    if (!(old & SPE) && spi_runs(s))
        spi_check_rate(p, c, n);
    if (!spi_runs(s) && s->busy)
        spi_stop(p, c, n);
}

static void spi_write_dr(nh_part *p, chip *c, int n, uint32_t value, int bytes) {
    spi *s = &c->spi[n];
    if (s->waits)
        nh_fault(p, "%s_DR is written while TXE = 0: the frame before is lost (RM 28.3.7)", SPI_NAME);
    if (bytes == 1 && (s->cr1 & DFF))
        nh_fault(p, "%s_DR is written 8 bits wide, but a frame has 16 (RM 28.5)", SPI_NAME);
    s->tx = (uint16_t)(s->cr1 & DFF ? value : value & 0xff);
    s->waits = true;
}

static void spi_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    spi *s = &c->spi[n];
    uint32_t at = reg & 3;
    switch (reg & ~3u) {
    case SPI_CR1:
        spi_write_cr1(p, c, n, merged(s->cr1, value, at, bytes) & 0xffff);
        break;
    case SPI_CR2:
        value = merged(s->cr2, value, at, bytes) & 0xf7;
        if (value & SPI_FRF)
            refuse(p, "TI mode of SPI (FRF in SPI_CR2)");
        s->cr2 = value & ~SPI_FRF;
        break;
    case SPI_SR: /* clears CRCERR, which never comes */
        s->status_read = true;
        break;
    case SPI_DR:
        spi_write_dr(p, c, n, value, bytes);
        break;
    case SPI_CRCPR:
        s->crcpr = merged(s->crcpr, value, at, bytes) & 0xffff;
        break;
    case SPI_I2SCFGR:
    case SPI_I2SPR:
        if (value & 0x0fbf && (reg & ~3u) == SPI_I2SCFGR)
            refuse(p, "I2S (SPI_I2SCFGR)");
        break;
    default:
        no_register(p, SPI_NAME, reg);
        return;
    }
    spi_check_select(p, c, n);
    spi_wire(p, c, n);
    if (!s->busy)
        spi_begin(p, c, n);
    spi_pads(p, c, n);
    spi_tell(p, c, n);
}

static const block_kind spi_kind = {
    .read = spi_read, .write = spi_write, .reset = spi_reset, .clock = spi_clock, .out = spi_out, .in = spi_in,
    /* NSS without a pin is taken for low: a controller that neither has it nor sets SSM and SSI gets a
     * mode fault. */
};
