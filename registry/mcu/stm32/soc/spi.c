/* spi.c - SPI1 to SPI3 as controllers with a line in each direction (RM chapter 42): frames of 4 to
 * 16 bits, FIFOs, select line, mode fault.
 *
 * They run by cycles of the bus clock, with an alarm for each edge of SCK. Left out and refused: the
 * other side of the bus (MSTR = 0), a single data line, receiving only, CRC, TI mode, pulses of
 * NSS, I2S. */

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
#define SPI_CR1_REFUSED 0xfc00u /* RXONLY, CRC, BIDIMODE, BIDIOE */
/* CR2 */
#define RXDMAEN BIT(0)
#define TXDMAEN BIT(1)
#define SSOE BIT(2)
#define SPI_CR2_REFUSED (BIT(3) | BIT(4) | BIT(13) | BIT(14)) /* NSSP, FRF, LDMA */
#define SPI_ERRIE BIT(5)
#define SPI_RXNEIE BIT(6)
#define SPI_TXEIE BIT(7)
#define FRXTH BIT(12)
/* SR */
#define SPI_RXNE BIT(0)
#define SPI_TXE BIT(1)
#define SPI_MODF BIT(5)
#define SPI_OVR BIT(6)
#define SPI_BSY BIT(7)

#define MISO_SETUP (4 * NH_NS)

static const uint8_t spi_blocks[SPIS] = {B_SPI1, B_SPI2, B_SPI3};
static const uint8_t spi_irqs[SPIS] = {IRQ_SPI1, IRQ_SPI2, IRQ_SPI3};
/* Requests to the DMA for receiving; those for sending follow them. */
static const uint8_t spi_requests[SPIS] = {DMA_SPI1_RX, DMA_SPI2_RX, DMA_SPI3_RX};
#define SPI_NAME blocks[spi_blocks[n]].name

static uint32_t spi_bits(const spi *s) {
    uint32_t size = s->cr2 >> 8 & 15;
    return size < 3 ? 8 : size + 1;
}
/* Bytes that a frame takes in the FIFOs */
static uint32_t spi_bytes(const spi *s) {
    return spi_bits(s) > 8 ? 2 : 1;
}
static bool spi_runs(const spi *s) {
    return (s->cr1 & (SPE | MSTR)) == (SPE | MSTR);
}
/* Half a period of SCK in cycles of HCLK, RM 42.9.1 */
static uint64_t spi_half(const chip *c, int n) {
    return (uint64_t)bus_cycles(c, spi_blocks[n]) << (c->comms.spi[n].cr1 >> 3 & 7);
}

static uint32_t spi_status(const spi *s) {
    uint32_t level = s->rx_count > 3 ? 3 : s->rx_count == 3 ? 2 : s->rx_count;
    uint32_t v = s->flags | level << 9 | (uint32_t)(s->tx_count > 2 ? 3 : s->tx_count) << 11;
    if (s->busy)
        v |= SPI_BSY;
    if (s->tx_count <= 2)
        v |= SPI_TXE;
    if (s->rx_count >= (s->cr2 & FRXTH ? 1 : 2))
        v |= SPI_RXNE;
    return v;
}

static void spi_tell(nh_part *p, chip *c, int n) {
    spi *s = &c->comms.spi[n];
    uint32_t v = spi_status(s);
    bool on = ((s->cr2 & SPI_TXEIE) && (v & SPI_TXE)) || ((s->cr2 & SPI_RXNEIE) && (v & SPI_RXNE)) ||
              ((s->cr2 & SPI_ERRIE) && (v & (SPI_OVR | SPI_MODF)));
    dma_ask(p, c, spi_requests[n], (s->cr2 & RXDMAEN) && (v & SPI_RXNE));
    dma_ask(p, c, spi_requests[n] + 1, (s->cr2 & TXDMAEN) && (v & SPI_TXE));
    if (on == s->calls)
        return;
    s->calls = on;
    irq_line(p, c, spi_irqs[n], on);
}

static nh_out spi_out(chip *c, int n, int signal) {
    const spi *s = &c->comms.spi[n];
    if (!spi_runs(s))
        return NH_Z;
    if (signal == SIG_SCK)
        return level_of((s->edge & 1) != !!(s->cr1 & CPOL));
    if (signal == SIG_MOSI)
        return level_of(s->mosi);
    /* RM 42.5.5: low from SPE = 1 to SPE = 0 */
    return signal == SIG_NSS && (s->cr2 & SSOE) && !(s->cr1 & SSM) ? NH_LOW : NH_Z;
}

static void spi_pads(nh_part *p, chip *c, int n) {
    pad_out(p, c, spi_blocks[n], SIG_MOSI);
    pad_out(p, c, spi_blocks[n], SIG_SCK);
    pad_out(p, c, spi_blocks[n], SIG_NSS);
}

/* The bit of the frame with this number on the wire */
static uint32_t spi_place(const spi *s, uint32_t bit) {
    return s->cr1 & LSBFIRST ? bit : spi_bits(s) - 1 - bit;
}

/* A frame begins if there is one. The first edge of SCK comes half a period later: the manual gives no
 * time between writing the data and that edge. */
static void spi_begin(nh_part *p, chip *c, int n, uint64_t now) {
    spi *s = &c->comms.spi[n];
    s->edge = 0;
    s->busy = spi_runs(s) && s->tx_count;
    if (!s->busy) {
        wait_cycle(c, WAIT_SPI1_EDGE + n, NEVER);
        return;
    }
    uint32_t bytes = spi_bytes(s);
    s->out = s->tx[0] | (bytes == 2 ? (uint32_t)s->tx[1] << 8 : 0);
    memmove(s->tx, s->tx + bytes, sizeof s->tx - bytes);
    s->tx_count -= bytes;
    s->in = 0;
    if (!(s->cr1 & CPHA)) {
        s->mosi = s->out >> spi_place(s, 0) & 1;
        pad_out(p, c, spi_blocks[n], SIG_MOSI);
    }
    s->next = now + spi_half(c, n);
    wait_cycle(c, WAIT_SPI1_EDGE + n, s->next);
}

/* RM 42.5.11: what finds no room is lost, and so is all that follows until OVR is cleared. */
static void spi_received(spi *s) {
    uint32_t bytes = spi_bytes(s);
    if (s->rx_count + bytes > SPI_FIFO || (s->flags & SPI_OVR)) {
        s->flags |= SPI_OVR;
        s->data_read = false;
        return;
    }
    s->rx[s->rx_count] = (uint8_t)s->in;
    if (bytes == 2)
        s->rx[s->rx_count + 1] = (uint8_t)(s->in >> 8);
    s->rx_count += bytes;
}

static void spi_edge(nh_part *p, chip *c, int n) {
    spi *s = &c->comms.spi[n];
    uint32_t bits = spi_bits(s), bit = s->edge / 2, second = s->edge & 1;
    s->edge++;
    pad_out(p, c, spi_blocks[n], SIG_SCK);
    if (second == (s->cr1 & CPHA)) {
        if (c->now - s->miso_at < MISO_SETUP && s->edge > 1)
            nh_fault(p, "MISO of %s changes %.1f ns before it is read, but has to stand for 4 ns (DS table 83)",
                     SPI_NAME, (double)(c->now - s->miso_at) / NH_NS);
        s->in |= (uint32_t)pad_seen(c, spi_blocks[n], SIG_MISO) << spi_place(s, bit);
        if (bit == bits - 1)
            spi_received(s);
    } else if (bit + second < bits) {
        s->mosi = s->out >> spi_place(s, bit + second) & 1;
        pad_out(p, c, spi_blocks[n], SIG_MOSI);
    }
    if (s->edge == 2 * bits) {
        spi_begin(p, c, n, s->next);
    } else {
        s->next += spi_half(c, n);
        wait_cycle(c, WAIT_SPI1_EDGE + n, s->next);
    }
    spi_tell(p, c, n);
}

/* RM 42.5.11: another controller has taken the bus, or so it looks. The manual does not say whether SPE
 * matters; here it does. */
static void spi_check_select(nh_part *p, chip *c, int n) {
    spi *s = &c->comms.spi[n];
    bool high = s->cr1 & SSM ? s->cr1 & SSI : pad_seen(c, spi_blocks[n], SIG_NSS);
    if (!spi_runs(s) || high || (!(s->cr1 & SSM) && (s->cr2 & SSOE)))
        return;
    s->flags |= SPI_MODF;
    s->status_read = false;
    s->cr1 &= ~(SPE | MSTR);
    s->busy = false;
    s->edge = 0;
    wait_cycle(c, WAIT_SPI1_EDGE + n, NEVER);
    spi_pads(p, c, n);
}

static void spi_in(nh_part *p, chip *c, int n, int signal, bool high) {
    if (signal == SIG_MISO)
        c->comms.spi[n].miso_at = c->now;
    if (signal != SIG_NSS || high)
        return;
    spi_check_select(p, c, n);
    spi_tell(p, c, n);
}

/* -------------------------------------------------------------- registers */

static void spi_reset(nh_part *p, chip *c, int n) {
    spi *s = &c->comms.spi[n];
    bool called = s->calls;
    *s = (spi){.cr2 = 0x0700, .crcpr = 7, .calls = called};
    wait_cycle(c, WAIT_SPI1_EDGE + n, NEVER);
    spi_pads(p, c, n);
    spi_tell(p, c, n);
}

/* DS table 83: the fastest SCK as controller in range 1 with 2.7 V or more, and in range 2 */
static void spi_check_rate(nh_part *p, const chip *c, int n) {
    double hertz = hclk(c) / 2 / (double)spi_half(c, n), top = c->pwr.range2 ? 13e6 : 75e6;
    if (hertz > top * 1.02)
        nh_fault(p, "SCK of %s runs at %.1f MHz, but %.0f MHz is the most (DS table 83)", SPI_NAME, hertz / 1e6,
                 top / 1e6);
}

static void spi_clock(nh_part *p, chip *c, int n) {
    spi *s = &c->comms.spi[n];
    if (!s->busy)
        return;
    if (!block_on(c, spi_blocks[n])) {
        nh_fault(p, "the clock of %s is switched off while it is sending", SPI_NAME);
        s->busy = false;
        s->edge = 0;
        wait_cycle(c, WAIT_SPI1_EDGE + n, NEVER);
    } else {
        spi_check_rate(p, c, n);
    }
}

static uint32_t spi_take(nh_part *p, chip *c, int n, int bytes) {
    spi *s = &c->comms.spi[n];
    uint32_t want = bytes == 1 ? 1 : 2;
    s->data_read = true;
    if (!s->rx_count)
        return s->last;
    if (want < spi_bytes(s) || want > s->rx_count)
        nh_fault(p, "%s_DR is read %u bits wide while the FIFO holds %u bytes in frames of %u bits (RM 42.5.9)",
                 SPI_NAME, (unsigned)(8 * want), (unsigned)s->rx_count, (unsigned)spi_bits(s));
    if (want > s->rx_count)
        want = s->rx_count;
    s->last = s->rx[0] | (want == 2 ? (uint32_t)s->rx[1] << 8 : 0);
    memmove(s->rx, s->rx + want, sizeof s->rx - want);
    s->rx_count -= want;
    spi_tell(p, c, n);
    return s->last;
}

static uint32_t spi_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    spi *s = &c->comms.spi[n];
    uint32_t value = 0;
    switch (reg & ~3u) {
    case SPI_DR:
        return reg & 3 ? 0 : spi_take(p, c, n, bytes);
    case SPI_SR:
        value = spi_status(s);
        s->status_read = true;
        if ((s->flags & SPI_OVR) && s->data_read) { /* RM 42.5.11 */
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
    spi *s = &c->comms.spi[n];
    uint32_t old = s->cr1, changed = old ^ value;
    if (value & SPI_CR1_REFUSED)
        refuse(p, "receiving only, CRC or a single data line of SPI (SPI_CR1)");
    value &= ~SPI_CR1_REFUSED;
    if ((value & SPE) && !(value & MSTR) && !(s->flags & SPI_MODF))
        refuse(p, "SPI that is clocked by others (MSTR = 0 in SPI_CR1)");
    if (s->busy && (changed & ~(SSI | SSM)))
        nh_fault(p, "%s_CR1 changes while a frame is on its way (RM 42.9.1)", SPI_NAME);
    else if ((old & value & SPE) && (changed & (CPOL | CPHA)))
        nh_fault(p, "CPOL or CPHA of %s changes while SPE = 1 (RM 42.5.6)", SPI_NAME);
    if (s->flags & SPI_MODF) {
        value &= ~(SPE | MSTR);
        if (s->status_read)
            s->flags &= ~SPI_MODF;
    }
    s->cr1 = value;
    if (!(old & SPE) && spi_runs(s))
        spi_check_rate(p, c, n);
    if (!spi_runs(s) && s->busy)
        spi_begin(p, c, n, c->cycle); /* ends */
}

static void spi_write_dr(nh_part *p, chip *c, int n, uint32_t value, int bytes) {
    spi *s = &c->comms.spi[n];
    uint32_t count = bytes == 1 ? 1 : 2;
    if (s->tx_count > 2) {
        nh_fault(p, "%s_DR is written while TXE = 0: the data are lost (RM 42.5.9)", SPI_NAME);
        return;
    }
    if (count < spi_bytes(s)) {
        nh_fault(p, "%s_DR is written 8 bits wide, but a frame has %u bits (RM 42.5.6)", SPI_NAME,
                 (unsigned)spi_bits(s));
        return;
    }
    s->tx[s->tx_count] = (uint8_t)value;
    if (count == 2)
        s->tx[s->tx_count + 1] = (uint8_t)(value >> 8);
    s->tx_count += count;
}

static void spi_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    spi *s = &c->comms.spi[n];
    uint32_t at = reg & 3;
    switch (reg & ~3u) {
    case SPI_CR1:
        spi_write_cr1(p, c, n, merged(s->cr1, value, at, bytes) & 0xffff);
        break;
    case SPI_CR2:
        value = merged(s->cr2, value, at, bytes) & 0x7fff;
        if (value & SPI_CR2_REFUSED)
            refuse(p, "TI mode or pulses of NSS of SPI (FRF, NSSP in SPI_CR2)");
        if (s->busy && ((s->cr2 ^ value) & 0x0f00))
            nh_fault(p, "the length of the frames of %s changes while one is on its way", SPI_NAME);
        if ((value >> 8 & 15) < 3) /* RM 42.9.2 */
            value |= 0x0700;
        s->cr2 = value & ~SPI_CR2_REFUSED;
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
    if (!s->busy)
        spi_begin(p, c, n, c->cycle);
    spi_pads(p, c, n);
    spi_tell(p, c, n);
}

static const block_kind spi_kind = {
    .read = spi_read, .write = spi_write, .reset = spi_reset, .clock = spi_clock, .out = spi_out, .in = spi_in,
    /* NSS without a pin is taken for low: a controller that neither has it nor sets SSM and SSI gets a
     * mode fault. */
};
