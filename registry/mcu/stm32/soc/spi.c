/* spi.c - SPI1 to SPI3 with a line in each direction (RM chapter 42), as controllers and as targets: frames
 * of 4 to 16 bits, FIFOs, select line, mode fault.
 *
 * A frame is a message, so RXNE comes with the last edge of SCK, half a period later than the manual
 * says for CPHA = 0; a target has it at the edge that reads the last bit. Left out and refused: a single data line,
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
#define SPI_CR1_REFUSED 0xfc00u /* RXONLY, CRC, BIDIMODE, BIDIOE */
/* CR2 */
#define RXDMAEN BIT(0)
#define TXDMAEN BIT(1)
#define SSOE BIT(2)
#define NSSP BIT(3)
#define SPI_CR2_REFUSED (BIT(4) | BIT(13) | BIT(14)) /* FRF, LDMA */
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

#ifdef CHIP_IS_G0
static const uint8_t spi_blocks[SPIS] = {B_SPI1, B_SPI2};
static const uint8_t spi_irqs[SPIS] = {IRQ_SPI1, IRQ_SPI2};
static const uint8_t spi_requests[SPIS] = {DMA_SPI1_RX, DMA_SPI2_RX}; /* TX is the next */
#else
static const uint8_t spi_blocks[SPIS] = {B_SPI1, B_SPI2, B_SPI3};
static const uint8_t spi_irqs[SPIS] = {IRQ_SPI1, IRQ_SPI2, IRQ_SPI3};
/* Requests to the DMA for receiving; those for sending follow them. */
static const uint8_t spi_requests[SPIS] = {DMA_SPI1_RX, DMA_SPI2_RX, DMA_SPI3_RX};
#endif
/* The table of the datasheet with the characteristics of SPI */
#ifdef CHIP_IS_G0
enum { DS_SPI = 70 };
#else
enum { DS_SPI = DS_TABLE(83) };
#endif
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
/* RM 42.5.12: NSS goes high behind each frame. */
static bool spi_pulses(const spi *s) {
    return spi_runs(s) && (s->cr2 & NSSP) && !(s->cr1 & CPHA);
}
/* Half a period of SCK in cycles of HCLK, RM 42.9.1 */
static uint64_t spi_half(const chip *c, int n) {
    return (uint64_t)bus_cycles(c, spi_blocks[n]) << (c->comms.spi[n].cr1 >> 3 & 7);
}

static uint32_t spi_status(const spi *s) {
    uint32_t level = s->rx_count > 3 ? 3 : s->rx_count == 3 ? 2 : s->rx_count;
    uint32_t v = s->flags | level << 9 | (uint32_t)(s->tx_count > 2 ? 3 : s->tx_count) << 11;
    /* The manual does not say what BSY does during a pulse: here it tells of data that wait for its end. */
    if (s->busy || (s->gap && s->tx_count))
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
    if (signal == SIG_MISO)
        return s->selected ? level_of(s->miso) : NH_Z;
    if (!spi_runs(s))
        return NH_Z;
    if (signal == SIG_SCK)
        return level_of(s->cr1 & CPOL);
    if (signal == SIG_MOSI)
        return level_of(s->mosi);
    /* RM 42.5.5: low from SPE = 1 to SPE = 0, but for the pulses */
    return signal == SIG_NSS && (s->cr2 & SSOE) && !(s->cr1 & SSM) ? level_of(s->raised && spi_pulses(s)) : NH_Z;
}

static void spi_pads(nh_part *p, chip *c, int n) {
    pad_out(p, c, spi_blocks[n], SIG_MOSI);
    pad_out(p, c, spi_blocks[n], SIG_SCK);
    pad_out(p, c, spi_blocks[n], SIG_NSS);
    pad_out(p, c, spi_blocks[n], SIG_MISO);
}

/* The frame that goes out next, and the same with room for another one */
static uint32_t spi_next(const spi *s) {
    return s->tx[0] | (spi_bytes(s) == 2 ? (uint32_t)s->tx[1] << 8 : 0);
}
static uint32_t spi_pull(spi *s) {
    uint32_t bytes = spi_bytes(s), out = spi_next(s);
    memmove(s->tx, s->tx + bytes, sizeof s->tx - bytes);
    s->tx_count -= bytes;
    return out;
}

/* Figure 619: from the edge that reads the last bit to the rise of NSS, from there to its fall, and from there to the
 * edge that reads the first bit it is one period of SCK each. The figure shows it with the pin; that the clock pauses
 * as long if SSM or SSOE keep NSS from its pin is taken from the bit, which knows no such condition. */
enum { NO_GAP, GAP_RISES, GAP_HIGH, GAP_FALLS };
static void spi_gap(nh_part *p, chip *c, int n, int gap, int halves) {
    spi *s = &c->comms.spi[n];
    s->gap = (uint8_t)gap;
    s->raised = gap == GAP_HIGH;
    pad_out(p, c, spi_blocks[n], SIG_NSS);
    wait_cycle(c, WAIT_SPI1_END + n, c->cycle + (uint64_t)halves * spi_half(c, n));
}

/* A frame begins if there is one. The first edge of SCK comes half a period later: the manual gives no
 * time between writing the data and that edge. */
static void spi_begin(nh_part *p, chip *c, int n) {
    spi *s = &c->comms.spi[n];
    s->on_wire = false;
    s->busy = spi_runs(s) && s->tx_count;
    if (!s->busy) {
        wait_cycle(c, WAIT_SPI1_END + n, NEVER);
        return;
    }
    if (s->raised && spi_pulses(s)) {
        spi_gap(p, c, n, GAP_FALLS, 1);
        return;
    }
    uint32_t bits = spi_bits(s), out = spi_pull(s);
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
    spi *s = &c->comms.spi[n];
    if (s->on_wire)
        talk_cut(p, c, TALK_SPI + n);
    s->on_wire = s->busy = false;
    s->gap = NO_GAP;
    wait_cycle(c, WAIT_SPI1_END + n, NEVER);
}

/* Pins that the runtime has to know */
static void spi_wire(nh_part *p, chip *c, int n) {
    spi *s = &c->comms.spi[n];
    int block = spi_blocks[n], sck = pin_with(c, block, SIG_SCK);
    nh_wire kind = sck == NH_NOWHERE || !(s->cr1 & MSTR) ? NH_NO_PORT : NH_SPI; /* a target lives from edges */
    if (talk_attach(p, c, TALK_SPI + n, kind, sck, pin_with(c, block, SIG_MOSI), pin_with(c, block, SIG_MISO)) &&
        s->on_wire) {
        s->on_wire = false; /* it goes on without anybody hearing it */
        wait_cycle(c, WAIT_SPI1_END + n, s->ends > c->cycle ? s->ends : c->cycle);
    }
}

/* RM 42.5.11: what finds no room is lost, and so is all that follows until OVR is cleared. */
static void spi_received(spi *s, uint32_t in) {
    uint32_t bytes = spi_bytes(s);
    if (s->rx_count + bytes > SPI_FIFO || (s->flags & SPI_OVR)) {
        s->flags |= SPI_OVR;
        s->data_read = false;
        return;
    }
    s->rx[s->rx_count] = (uint8_t)in;
    if (bytes == 2)
        s->rx[s->rx_count + 1] = (uint8_t)(in >> 8);
    s->rx_count += bytes;
}

static void spi_over(nh_part *p, chip *c, int n, uint32_t in) {
    spi *s = &c->comms.spi[n];
    s->mosi = s->last_bit;
    pad_out(p, c, spi_blocks[n], SIG_MOSI);
    spi_received(s, pad_connected(c, spi_blocks[n], SIG_MISO) ? in : 0);
    if (spi_pulses(s)) {
        s->on_wire = s->busy = false;
        spi_gap(p, c, n, GAP_RISES, 1);
    } else {
        spi_begin(p, c, n);
    }
    spi_tell(p, c, n);
}

static void spi_heard(nh_part *p, chip *c, int n, const nh_msg *m) {
    if (c->comms.spi[n].on_wire)
        spi_over(p, c, n, nh_value(m));
}

/* A step of the pulse; or no pin has SCK, so nothing can answer. */
static void spi_unheard(nh_part *p, chip *c, int n) {
    spi *s = &c->comms.spi[n];
    if (!s->gap) {
        spi_over(p, c, n, 0);
        return;
    }
    if (s->gap == GAP_RISES) {
        spi_gap(p, c, n, GAP_HIGH, 2);
        return;
    }
    s->gap = NO_GAP;
    spi_begin(p, c, n);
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
    spi_stop(p, c, n);
    spi_pads(p, c, n);
}

/* ------------------------------------------------------------- the target
 *
 * It lives from the edges at its pins, so what it does and when has the times of the wire: a frame may stop anywhere,
 * and the program may write its answer until the clock begins. */

static uint32_t spi_bit(const spi *s, uint32_t word, uint32_t n) {
    return word >> (s->cr1 & LSBFIRST ? n : spi_bits(s) - 1 - n) & 1;
}

/* Without CPHA the first bit is on the wire before the clock, RM figure 612: it is that of the frame which would go
 * now. */
static void spi_offers(spi *s) {
    if (s->selected && !s->busy && !s->holds && !(s->cr1 & CPHA))
        s->miso = spi_bit(s, s->tx_count ? spi_next(s) : s->sent, 0);
}

/* What the pins and registers say now: whether it is selected, and the first bit of its answer. */
static void spi_looks(nh_part *p, chip *c, int n) {
    spi *s = &c->comms.spi[n];
    int block = spi_blocks[n];
    bool rest = s->cr1 & CPOL;
    bool there = pad_connected(c, block, SIG_SCK);
    bool on = (s->cr1 & (SPE | MSTR)) == SPE && block_on(c, block) &&
              !(s->cr1 & SSM ? s->cr1 & SSI : pad_seen(c, block, SIG_NSS));
    if (!on || !there)
        s->astray = false;
    else if ((s->cr1 & SSM || pad_connected(c, block, SIG_NSS)) && (!s->selected || !s->sck_there))
        s->astray = s->sck != rest;
    s->sck_there = there;
    if (on && !s->selected)
        s->chosen = c->cycle;
    if (!on && s->selected) {
        if (s->busy && (s->cr1 & SPE) && block_on(c, block))
            nh_fault(p,
                     "NSS of %s goes high after %u of the %u bits of a frame: what the chip makes of the rest no "
                     "document says",
                     SPI_NAME, (unsigned)s->count, (unsigned)spi_bits(s));
        s->busy = s->holds = false;
    }
    s->selected = on;
    spi_offers(s);
}

/* The same tables: the fastest SCK that a target follows with an answer */
static void spi_check_clock(nh_part *p, const chip *c, int n, nh_time period) {
    double hertz = 1e12 / (double)period, half = hclk(c) / 2 / bus_cycles(c, spi_blocks[n]);
    bool strong = nh_volts(p, PIN_VDD) >= 2.7;
#ifdef CHIP_IS_G0
    double top = c->pwr.range2 ? 8e6 : strong ? 32e6 : 25e6;
#else
    double top = c->pwr.range2 ? 13e6 : strong ? 41e6 : 27e6;
#endif
    top = half < top ? half : top;
    if (hertz > top * 1.02)
        nh_fault(p,
                 "SCK comes to %s at %.1f MHz, but %.1f MHz is the most for a target here (DS table %d, " CITE(
                     "42.2", "35.2") ")",
                 SPI_NAME, hertz / 1e6, top / 1e6, DS_SPI);
}

static void spi_frame_begins(nh_part *p, chip *c, int n) {
    spi *s = &c->comms.spi[n];
    if (!(s->cr1 & SSM) && c->cycle - s->chosen < 4 * (uint64_t)bus_cycles(c, spi_blocks[n]))
        nh_fault(p, "SCK of %s begins less than 4 periods of PCLK after NSS (DS table %d)", SPI_NAME, DS_SPI);
    if (s->tx_count)
        s->sent = spi_pull(s);
    else if (pad_connected(c, spi_blocks[n], SIG_MISO))
        nh_note_once(p,
                     "%s has nothing to answer: nothing was written to SPI_DR before a frame began, so the last one "
                     "goes out again. No flag says so (" CITE("42.5.9", "35.5.9") ")",
                     SPI_NAME);
    s->busy = true;
    s->count = 0;
    s->in = 0;
}

/* An edge of SCK */
static void spi_clocked(nh_part *p, chip *c, int n, bool high) {
    spi *s = &c->comms.spi[n];
    bool leading = high != !!(s->cr1 & CPOL), reads = leading == !(s->cr1 & CPHA);
    if (s->astray)
        nh_fault(p,
                 "%s was selected while SCK was %s, but by its CPOL the clock rests %s (" CITE(
                     "42.5.6", "35.5.6") "): the other side has another "
                                         "mode, or the clock has no pull",
                 SPI_NAME, high ? "low" : "high", high ? "high" : "low");
    s->astray = false;
    if (leading) {
        if (!s->busy)
            spi_frame_begins(p, c, n);
        else if (c->now > s->rose)
            spi_check_clock(p, c, n, c->now - s->rose);
        s->rose = c->now;
    }
    if (!s->busy) {
        s->holds = false;
        spi_offers(s);
    } else if (!reads) {
        s->miso = spi_bit(s, s->sent, s->count);
    } else {
        s->in = s->cr1 & LSBFIRST ? s->in | (uint32_t)pad_seen(c, spi_blocks[n], SIG_MOSI) << s->count
                                  : s->in << 1 | pad_seen(c, spi_blocks[n], SIG_MOSI);
        if (++s->count == spi_bits(s)) {
            s->busy = false;
            s->holds = !(s->cr1 & CPHA);
            spi_received(s, s->in);
        }
    }
    pad_out(p, c, spi_blocks[n], SIG_MISO);
    spi_tell(p, c, n);
}

static void spi_in(nh_part *p, chip *c, int n, int signal, bool high) {
    spi *s = &c->comms.spi[n];
    if (signal != SIG_NSS)
        spi_wire(p, c, n);
    if (signal == SIG_SCK) {
        bool edge = high != s->sck && s->sck_there && pad_connected(c, spi_blocks[n], SIG_SCK);
        s->sck = high;
        if (edge && s->selected) {
            spi_clocked(p, c, n, high);
            return;
        }
    }
    if (signal == SIG_NSS && !high)
        spi_check_select(p, c, n);
    spi_looks(p, c, n);
    pad_out(p, c, spi_blocks[n], SIG_MISO);
    spi_tell(p, c, n);
}

/* -------------------------------------------------------------- registers */

static void spi_reset(nh_part *p, chip *c, int n) {
    spi *s = &c->comms.spi[n];
    bool called = s->calls;
    bool on_wire = s->on_wire;
    *s = (spi){.cr2 = 0x0700, .crcpr = 7, .calls = called, .on_wire = on_wire};
    spi_stop(p, c, n);
    s->sck = pad_seen(c, spi_blocks[n], SIG_SCK);
    spi_wire(p, c, n);
    spi_looks(p, c, n);
    spi_pads(p, c, n);
    spi_tell(p, c, n);
}

/* DS table 83, DS12992 table 70: the fastest SCK as controller in range 1 with 2.7 V or more, and in range 2 */
static void spi_check_rate(nh_part *p, const chip *c, int n) {
#ifdef CHIP_IS_G0
    double top = c->pwr.range2 ? 8e6 : 32e6;
#else
    double top = c->pwr.range2 ? 13e6 : 75e6;
#endif
    double hertz = hclk(c) / 2 / (double)spi_half(c, n);
    if (hertz > top * 1.02)
        nh_fault(p, "SCK of %s runs at %.1f MHz, but %.0f MHz is the most (DS table %d)", SPI_NAME, hertz / 1e6,
                 top / 1e6, DS_SPI);
}

static void spi_clock(nh_part *p, chip *c, int n) {
    spi *s = &c->comms.spi[n];
    bool on = block_on(c, spi_blocks[n]);
    if (s->busy && !on) {
        nh_fault(p, "the clock of %s is switched off while a frame is on its way", SPI_NAME);
        spi_stop(p, c, n);
    } else if (s->gap && !on) {
        spi_stop(p, c, n);
    } else if (s->busy && spi_runs(s)) {
        spi_check_rate(p, c, n);
    }
    if (s->selected == on || (s->cr1 & (SPE | MSTR)) != SPE)
        return;
    spi_looks(p, c, n);
    pad_out(p, c, spi_blocks[n], SIG_MISO);
}

static uint32_t spi_take(nh_part *p, chip *c, int n, int bytes) {
    spi *s = &c->comms.spi[n];
    uint32_t want = bytes == 1 ? 1 : 2;
    s->data_read = true;
    if (!s->rx_count)
        return s->last;
    if (want < spi_bytes(s) || want > s->rx_count)
        nh_fault(p,
                 "%s_DR is read %u bits wide while the FIFO holds %u bytes in frames of %u bits (" CITE("42.5.9",
                                                                                                        "35.5.9") ")",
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
    if (s->busy && (changed & ~(SSI | SSM)))
        nh_fault(p, "%s_CR1 changes while a frame is on its way (" CITE("42.9.1", "35.9.1") ")", SPI_NAME);
    else if ((old & value & SPE) && (changed & (CPOL | CPHA)))
        nh_fault(p, "CPOL or CPHA of %s changes while SPE = 1 (" CITE("42.5.6", "35.5.6") ")", SPI_NAME);
    if (s->flags & SPI_MODF) {
        value &= ~(SPE | MSTR);
        if (s->status_read)
            s->flags &= ~SPI_MODF;
    }
    s->cr1 = value;
    if (!(old & SPE) && spi_runs(s)) {
        s->raised = false;
        spi_check_rate(p, c, n);
    }
    if ((s->busy || s->gap) && ((old ^ s->cr1) & (SPE | MSTR)))
        spi_stop(p, c, n);
}

static void spi_write_dr(nh_part *p, chip *c, int n, uint32_t value, int bytes) {
    spi *s = &c->comms.spi[n];
    uint32_t count = bytes == 1 ? 1 : 2;
    if (s->tx_count > 2) {
        nh_fault(p, "%s_DR is written while TXE = 0: the data are lost (" CITE("42.5.9", "35.5.9") ")", SPI_NAME);
        return;
    }
    if (count < spi_bytes(s)) {
        nh_fault(p, "%s_DR is written 8 bits wide, but a frame has %u bits (" CITE("42.5.6", "35.5.6") ")", SPI_NAME,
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
            refuse(
                p,
                "TI mode or an odd number of bytes that the DMA packs in pairs (FRF, LDMA_RX and LDMA_TX in SPI_CR2)");
        if ((s->cr1 & SPE) && ((s->cr2 ^ value) & NSSP))
            nh_fault(p, "NSSP of %s changes while SPE = 1 (" CITE("42.9.2", "35.9.2") ")", SPI_NAME);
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
    spi_wire(p, c, n);
    spi_looks(p, c, n);
    if (!s->busy && !s->gap)
        spi_begin(p, c, n);
    spi_pads(p, c, n);
    spi_tell(p, c, n);
}

static const block_kind spi_kind = {
    .read = spi_read, .write = spi_write, .reset = spi_reset, .clock = spi_clock, .out = spi_out, .in = spi_in,
    /* NSS without a pin is taken for low: a controller that neither has it nor sets SSM and SSI gets a
     * mode fault. */
};
