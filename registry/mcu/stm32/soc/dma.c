/* dma.c - the DMA controllers (RM chapter 12) and the multiplexer that brings them the requests of the
 * peripherals (DMAMUX, chapter 13). Channels count from 0 through both controllers, as those of the
 * multiplexer do.
 *
 * A request is either a level, which the peripheral takes back once its data register has been used,
 * or something that has happened and is remembered until it is served. */

#include REQUESTS_FILE

enum { DMA_ISR = 0x00, DMA_IFCR = 0x04, DMA_CHANNEL_1 = 0x08, DMA_STRIDE = 0x14 };
enum { DMA_CCR = 0x00, DMA_CNDTR = 0x04, DMA_CPAR = 0x08, DMA_CMAR = 0x0c };
/* CCR; TCIE, HTIE and TEIE are the same bits as the flags below. */
#define DMA_EN BIT(0)
#define DMA_DIR BIT(4)
#define DMA_CIRC BIT(5)
#define DMA_PINC BIT(6)
#define DMA_MINC BIT(7)
#define DMA_MEM2MEM BIT(14)
/* ISR, for each channel; the first is set along with any of the others. */
#define GIF BIT(0)
#define TCIF BIT(1)
#define HTIF BIT(2)
#define TEIF BIT(3)

/* Cycles that one transfer takes: a cycle for the arbitration, a read and a write of two cycles each
 * (12.4.2). An access to a slow bus takes longer, which is not modelled. */
enum { TRANSFER = 5 };

static bool dma_requested(const chip *c, int channel) {
    uint32_t from = c->dma.mux[channel] & 127;
    if (c->dma.ccr[channel] & DMA_MEM2MEM)
        return true;
    return from && ((c->dma.asks[from >> 5] | c->dma.pulses[from >> 5]) >> (from & 31) & 1);
}

/* 12.4.4: by PL, then the lower number */
static int dma_choice(const chip *c, int unit) {
    int best = -1;
    for (int i = unit * DMA_CHANNELS; i < (unit + 1) * DMA_CHANNELS; i++) {
        uint32_t ccr = c->dma.ccr[i];
        if (!(ccr & DMA_EN) || !c->dma.left[i] || !dma_requested(c, i))
            continue;
        if (best < 0 || (ccr >> 12 & 3) > (c->dma.ccr[best] >> 12 & 3))
            best = i;
    }
    return best;
}

/* Something may have to be moved. */
static void dma_look(chip *c) {
    for (int unit = 0; unit < DMAS; unit++)
        if (block_on(c, B_DMA1 + unit) && c->due[WAIT_DMA1 + unit] == NEVER && dma_choice(c, unit) >= 0)
            wait_cycle(c, WAIT_DMA1 + unit, c->cycle + TRANSFER);
}

static void dma_ask(nh_part *p, chip *c, int request, bool on) {
    (void)p;
    uint32_t *word = &c->dma.asks[request >> 5], bit = BIT(request & 31);
    if (on == ((*word & bit) != 0))
        return;
    *word ^= bit;
    if (on)
        dma_look(c);
}

static void dma_pulse(nh_part *p, chip *c, int request) {
    (void)p;
    if (!request)
        return;
    c->dma.pulses[request >> 5] |= BIT(request & 31);
    dma_look(c);
}

static void dma_forget(chip *c, int request) {
    c->dma.pulses[request >> 5] &= ~BIT(request & 31);
}

static void dma_irqs(nh_part *p, chip *c) {
    for (int i = 0; i < DMA_ALL; i++) {
        int unit = i / DMA_CHANNELS, k = i % DMA_CHANNELS;
        uint32_t flags = c->dma.isr[unit] >> 4 * k & 15;
        irq_share(p, c, dma_irq(unit, k), i, flags & c->dma.ccr[i] & (TCIF | HTIF | TEIF));
    }
}

static void dma_raise(chip *c, int channel, uint32_t flags) {
    c->dma.isr[channel / DMA_CHANNELS] |= (flags | GIF) << 4 * (channel % DMA_CHANNELS);
}

static void dma_transfer(nh_part *p, chip *c, int channel) {
    uint32_t ccr = c->dma.ccr[channel], n = c->dma.done[channel], from_mux = c->dma.mux[channel] & 127;
    int psize = 1 << (ccr >> 8 & 3), msize = 1 << (ccr >> 10 & 3);
    uint32_t paddr = c->dma.par[channel] + (ccr & DMA_PINC ? n * (uint32_t)psize : 0);
    uint32_t maddr = c->dma.mar[channel] + (ccr & DMA_MINC ? n * (uint32_t)msize : 0);
    bool to_peripheral = ccr & DMA_DIR;
    uint32_t from = to_peripheral ? maddr : paddr, to = to_peripheral ? paddr : maddr;
    int from_size = to_peripheral ? msize : psize, to_size = to_peripheral ? psize : msize;
    dma_forget(c, (int)from_mux);
    c->dma.moves = true;
    c->dma.bad = false;
    /* Table 87: what the target takes beyond the source's width is zero. */
    uint32_t value = bus_read(p, c, from, from_size);
    if (!c->dma.bad)
        bus_write(p, c, to, value & lanes(to_size), to_size);
    c->dma.moves = false;
    if (c->dma.bad) {
        c->dma.ccr[channel] &= ~DMA_EN; /* 12.4.7 */
        dma_raise(c, channel, TEIF);
        return;
    }
    c->dma.done[channel]++;
    c->dma.left[channel]--;
    if (c->dma.done[channel] == c->dma.block[channel] / 2)
        dma_raise(c, channel, HTIF);
    if (c->dma.left[channel])
        return;
    dma_raise(c, channel, TCIF);
    adc_moved(p, c, (int)from_mux);
    if ((ccr & DMA_CIRC) && !(ccr & DMA_MEM2MEM)) {
        c->dma.left[channel] = c->dma.block[channel];
        c->dma.done[channel] = 0;
    }
}

static void dma_due(nh_part *p, chip *c, int unit) {
    int channel = block_on(c, B_DMA1 + unit) ? dma_choice(c, unit) : -1;
    if (channel >= 0)
        dma_transfer(p, c, channel);
    dma_irqs(p, c);
    dma_look(c);
}

/* -------------------------------------------------------------- registers */

static void dma_reset(nh_part *p, chip *c, int unit) {
    size_t from = (size_t)unit * DMA_CHANNELS;
    memset(c->dma.ccr + from, 0, DMA_CHANNELS * sizeof *c->dma.ccr);
    memset(c->dma.left + from, 0, DMA_CHANNELS * sizeof *c->dma.left);
    memset(c->dma.par + from, 0, DMA_CHANNELS * sizeof *c->dma.par);
    memset(c->dma.mar + from, 0, DMA_CHANNELS * sizeof *c->dma.mar);
    c->dma.isr[unit] = 0;
    wait_cycle(c, WAIT_DMA1 + unit, NEVER);
    dma_irqs(p, c);
}

/* The place in the state that a register of a channel has, or NULL */
static uint32_t *dma_register(chip *c, int unit, uint32_t reg, int *channel) {
    int k = (int)(reg - DMA_CHANNEL_1) / DMA_STRIDE;
    if (reg < DMA_CHANNEL_1 || k >= DMA_CHANNELS)
        return NULL;
    *channel = k += unit * DMA_CHANNELS;
    switch ((reg - DMA_CHANNEL_1) % DMA_STRIDE) {
    case DMA_CCR:
        return &c->dma.ccr[k];
    case DMA_CNDTR:
        return &c->dma.left[k];
    case DMA_CPAR:
        return &c->dma.par[k];
    case DMA_CMAR:
        return &c->dma.mar[k];
    }
    return NULL;
}

static uint32_t dma_read(nh_part *p, chip *c, int unit, uint32_t reg, int bytes) {
    int channel;
    uint32_t word = reg & ~3u;
    const uint32_t *from = dma_register(c, unit, word, &channel);
    uint32_t value = from ? *from : word == DMA_ISR ? c->dma.isr[unit] : 0;
    stays(p, c, NEVER);
    if (!from && word > DMA_IFCR)
        no_register(p, blocks[B_DMA1 + unit].name, reg);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void write_dma_ccr(nh_part *p, chip *c, int channel, uint32_t value) {
    uint32_t old = c->dma.ccr[channel];
    int unit = channel / DMA_CHANNELS + 1, number = channel % DMA_CHANNELS + 1;
    if ((old & value & DMA_EN) && ((old ^ value) & 0x7ff0))
        nh_fault(p, "channel %d of DMA%d is set up while it is enabled (" CITE("12.6.3", "10.6.3") ")", number, unit);
    if ((value >> 8 & 3) == 3 || (value >> 10 & 3) == 3)
        nh_fault(p, "channel %d of DMA%d is set to the reserved width 11b", number, unit);
    c->dma.ccr[channel] = value & 0x7fff;
    if (!(value & ~old & DMA_EN))
        return;
    c->dma.done[channel] = 0;
    c->dma.block[channel] = c->dma.left[channel];
    uint32_t psize = 1u << (value >> 8 & 3), msize = 1u << (value >> 10 & 3);
    if (c->dma.par[channel] % psize || c->dma.mar[channel] % msize)
        nh_fault(p, "the addresses of channel %d of DMA%d do not fit its widths (" CITE("12.6.5", "10.6.5") ")", number,
                 unit);
    if (!(value & DMA_MEM2MEM) && !(c->dma.mux[channel] & 127))
        nh_fault(p,
                 "channel %d of DMA%d is enabled, but DMAMUX selects no request for it (" CITE("13.4.4", "11.4.4") ")",
                 number, unit);
}

static void dma_write(nh_part *p, chip *c, int unit, uint32_t reg, uint32_t value, int bytes) {
    int channel;
    uint32_t word = reg & ~3u, *to = dma_register(c, unit, word, &channel);
    if (word == DMA_IFCR) {
        value <<= 8 * (reg & 3);
        for (int k = 0; k < DMA_CHANNELS; k++)
            if (value >> 4 * k & GIF)
                value |= 15u << 4 * k; /* 12.6.2, CGIFx */
        uint32_t *isr = &c->dma.isr[unit];
        *isr &= ~value;
        for (int k = 0; k < DMA_CHANNELS; k++)
            if (!(*isr >> 4 * k & (TCIF | HTIF | TEIF)))
                *isr &= ~(GIF << 4 * k);
    } else if (!to) {
        no_register(p, blocks[B_DMA1 + unit].name, reg);
    } else {
        value = merged(*to, value, reg & 3, bytes);
        if (to == &c->dma.ccr[channel])
            write_dma_ccr(p, c, channel, value);
        else if (c->dma.ccr[channel] & DMA_EN)
            nh_fault(p,
                     "a register of channel %d of DMA%d is written while it is enabled (" CITE("12.6.4", "10.6.4") ")",
                     channel % DMA_CHANNELS + 1, unit + 1);
        else
            *to = to == &c->dma.left[channel] ? value & 0xffff : value;
    }
    dma_irqs(p, c);
    dma_look(c);
}

/* Time does not go on for a controller without a clock. */
static void dma_clock(nh_part *p, chip *c, int unit) {
    (void)p;
    (void)unit;
    dma_look(c);
}

static const block_kind dma_kind = {.read = dma_read, .write = dma_write, .reset = dma_reset, .clock = dma_clock};

/* ----------------------------------------------------------------- DMAMUX */

enum { MUX_CSR = 0x80, MUX_CFR = 0x84, MUX_RG0 = 0x100, MUX_RGCFR = 0x144 };

static uint32_t mux_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    stays(p, c, NEVER);
    if (word < 4 * DMA_ALL)
        return c->dma.mux[word / 4] >> 8 * (reg & 3) & lanes(bytes);
    if (word < MUX_CSR || word > MUX_RGCFR)
        no_register(p, "DMAMUX1", reg);
    return 0;
}

static void mux_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    if (word < 4 * DMA_ALL) {
        int channel = (int)word / 4;
        value = merged(c->dma.mux[channel], value, reg & 3, bytes);
        if (value & (BIT(8) | BIT(16)))
            refuse(p, "synchronizing DMA requests (SE and SOIE in DMAMUX_CxCR)");
        uint32_t from = value & 127;
        if (from && from < 5)
            refuse(p, "the generator of DMA requests (DMAMUX_RGxCR)");
        for (int i = 0; from && i < DMA_ALL; i++)
            if (i != channel && (c->dma.mux[i] & 127) == from && (c->dma.ccr[i] & DMA_EN))
                nh_fault(p, "DMAMUX gives the request %u to two channels (" CITE("13.4.4", "11.4.4") ")",
                         (unsigned)from);
        /* Only what is refused here listens to the events of EGE. */
        c->dma.mux[channel] = value & (127 | BIT(9));
        dma_look(c);
    } else if (word >= MUX_RG0 && word < MUX_RGCFR) {
        if (value)
            refuse(p, "the generator of DMA requests (DMAMUX_RGxCR)");
    } else if (word != MUX_CSR && word != MUX_CFR && word != MUX_RGCFR) {
        no_register(p, "DMAMUX1", reg);
    }
}

static void mux_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    memset(c->dma.mux, 0, sizeof c->dma.mux);
}

static const block_kind mux_kind = {.read = mux_read, .write = mux_write, .reset = mux_reset};
