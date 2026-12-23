/* dma.c - the DMA controller with its 7 channels (RM chapter 8). Here channels count from 0. */

enum { DMA_INTFR = 0x00, DMA_INTFCR = 0x04, DMA_CHANNELS = 0x08, DMA_STRIDE = 0x14 };
enum { DMA_CFGR = 0x00, DMA_CNTR = 0x04, DMA_PADDR = 0x08, DMA_MADDR = 0x0c };
/* CFGR; TCIE, HTIE and TEIE are the same bits as the flags below */
#define D_EN BIT(0)
#define D_DIR BIT(4)
#define CIRC BIT(5)
#define PINC BIT(6)
#define MINC BIT(7)
#define MEM2MEM BIT(14)
/* INTFR, for each channel; the first is set along with any of the others */
#define GIF BIT(0)
#define TCIF BIT(1)
#define HTIF BIT(2)
#define TEIF BIT(3)

/* Cycles that one transfer takes. The manual gives none; so many take the
 * arbitration, a read and a write on an STM32F1. */
enum { TRANSFER = 5 };

/* RM table 8-3: requests of the timers, as bits of their INTFR */
static const uint32_t timer_requests[7][2] = {
    {0, CCIF(2)},   {CCIF(0), UIF}, {CCIF(1), 0},           {CCIF(3) | TIF | COMIF, 0},
    {UIF, CCIF(0)}, {CCIF(2), 0},   {0, CCIF(1) | CCIF(3)},
};
enum { DMA_ADC = 0, DMA_USART_TX = 3, DMA_USART_RX = 4, DMA_I2C_TX = 5, DMA_I2C_RX = 6 };

static uint32_t dma_left(const chip *c, int channel) {
    return c->dma.cntr[channel];
}

static bool dma_requested(const chip *c, int channel) {
    const uint32_t *of = timer_requests[channel];
    if (c->dma.cfgr[channel] & MEM2MEM)
        return true;
    if ((c->tim[0].requests & of[0]) || (c->tim[1].requests & of[1]))
        return true;
    switch (channel) {
    case DMA_ADC:
        return c->adc.request;
    case DMA_USART_TX:
        return (c->usart.ctlr3 & DMAT) && (c->usart.statr & TXE) && transmits(c);
    case DMA_USART_RX:
        return (c->usart.ctlr3 & DMAR) && (c->usart.statr & RXNE);
    case DMA_I2C_TX:
        return (c->i2c.ctlr2 & DMAEN) && (c->i2c.star1 & TxE);
    case DMA_I2C_RX:
        return (c->i2c.ctlr2 & DMAEN) && (c->i2c.star1 & RxNE);
    }
    return false;
}

/* The channel to serve next, or -1: by PL, then the lower number (RM 8.2.1). */
static int dma_choice(const chip *c) {
    int best = -1;
    for (int i = 0; i < 7; i++) {
        uint32_t cfgr = c->dma.cfgr[i];
        if (!(cfgr & D_EN) || !c->dma.cntr[i] || !dma_requested(c, i))
            continue;
        if (best < 0 || (cfgr >> 12 & 3) > (c->dma.cfgr[best] >> 12 & 3))
            best = i;
    }
    return best;
}

/* Something may have to be moved. */
static void dma_look(chip *c) {
    if ((c->ahb_on & AHB_DMA) && c->due[WAIT_DMA] == NEVER && dma_choice(c) >= 0)
        wait_for(c, WAIT_DMA, c->cycle + TRANSFER);
}

static void dma_irqs(chip *c) {
    for (int i = 0; i < 7; i++) {
        uint32_t flags = c->dma.intfr >> (4 * i) & 15;
        irq_line(c, IRQ_DMA + i, flags & c->dma.cfgr[i] & (TCIF | HTIF | TEIF));
    }
}

static void dma_raise(chip *c, int channel, uint32_t flags) {
    c->dma.intfr |= (flags | GIF) << (4 * channel);
}

/* The peripheral takes a request back once its data register has been used; a
 * timer forgets it when it is served. */
static void dma_served(chip *c, int channel) {
    for (int n = 0; n < 2; n++)
        c->tim[n].requests &= ~timer_requests[channel][n];
}

/* Peripherals see accesses of whole words, whatever PSIZE says. */
static int bus_width(uint32_t addr, int bytes) {
    return addr >> 28 == 4 ? 4 : bytes;
}

static void dma_transfer(nh_part *p, chip *c, int channel) {
    uint32_t cfgr = c->dma.cfgr[channel], n = c->dma.done[channel];
    int psize = 1 << (cfgr >> 8 & 3), msize = 1 << (cfgr >> 10 & 3);
    /* RM 8.3.5 and 8.3.6: the lowest bits of an address that does not fit are ignored. */
    uint32_t paddr = (c->dma.paddr[channel] & ~(uint32_t)(psize - 1)) + (cfgr & PINC ? n * (uint32_t)psize : 0);
    uint32_t maddr = (c->dma.maddr[channel] & ~(uint32_t)(msize - 1)) + (cfgr & MINC ? n * (uint32_t)msize : 0);
    bool to_peripheral = cfgr & D_DIR;
    uint32_t from = to_peripheral ? maddr : paddr, to = to_peripheral ? paddr : maddr;
    int from_size = to_peripheral ? msize : psize, to_size = to_peripheral ? psize : msize;
    uint32_t value = bus_read(p, c, from, bus_width(from, from_size)) & (~0u >> (32 - 8 * from_size));
    bool bad = c->bad_access;
    if (!bad)
        bus_write(p, c, to, value & (~0u >> (32 - 8 * to_size)), bus_width(to, to_size));
    dma_served(c, channel);
    if (bad || c->bad_access) {
        c->dma.cfgr[channel] &= ~D_EN;
        dma_raise(c, channel, TEIF);
        return;
    }
    c->dma.done[channel]++;
    c->dma.cntr[channel]--;
    if (c->dma.done[channel] == c->dma.block[channel] / 2)
        dma_raise(c, channel, HTIF);
    if (c->dma.cntr[channel])
        return;
    dma_raise(c, channel, TCIF);
    if ((cfgr & CIRC) && !(cfgr & MEM2MEM)) {
        c->dma.cntr[channel] = c->dma.block[channel];
        c->dma.done[channel] = 0;
    }
}

static void dma_due(nh_part *p, chip *c) {
    int channel = dma_choice(c);
    if (channel >= 0)
        dma_transfer(p, c, channel);
    dma_irqs(c);
    dma_look(c);
}

/* -------------------------------------------------------------- registers */

static uint32_t dma_read(nh_part *p, chip *c, uint32_t reg) {
    stays(p, c, NEVER);
    if (reg == DMA_INTFR)
        return c->dma.intfr;
    if (reg == DMA_INTFCR)
        return 0;
    int channel = (int)(reg - DMA_CHANNELS) / DMA_STRIDE;
    switch ((reg - DMA_CHANNELS) % DMA_STRIDE) {
    case DMA_CFGR:
        return c->dma.cfgr[channel];
    case DMA_CNTR:
        return c->dma.cntr[channel];
    case DMA_PADDR:
        return c->dma.paddr[channel];
    case DMA_MADDR:
        return c->dma.maddr[channel];
    }
    no_register(p, "the DMA controller", reg);
    return 0;
}

static void write_cfgr(nh_part *p, chip *c, int channel, uint32_t value) {
    uint32_t old = c->dma.cfgr[channel];
    if ((old & value & D_EN) && ((old ^ value) & 0x7ff0))
        nh_fault(p, "DMA channel %d is set up while it is enabled (RM 8.3.3)", channel + 1);
    if ((value >> 8 & 3) == 3 || (value >> 10 & 3) == 3)
        nh_fault(p, "DMA channel %d is set to the reserved width 11b", channel + 1);
    c->dma.cfgr[channel] = value & 0x7fff;
    if (value & ~old & D_EN) {
        c->dma.done[channel] = 0;
        c->dma.block[channel] = c->dma.cntr[channel];
        uint32_t psize = 1u << (value >> 8 & 3), msize = 1u << (value >> 10 & 3);
        if (c->dma.paddr[channel] % psize || c->dma.maddr[channel] % msize)
            nh_fault(p, "the addresses of DMA channel %d do not fit its widths", channel + 1);
    }
}

static void dma_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    int channel = (int)(reg - DMA_CHANNELS) / DMA_STRIDE;
    uint32_t which = (reg - DMA_CHANNELS) % DMA_STRIDE;
    if (reg == DMA_INTFCR) {
        /* RM 8.3.2: CGIFx takes the others along. */
        for (int i = 0; i < 7; i++)
            if (value >> (4 * i) & GIF)
                value |= 15u << (4 * i);
        c->dma.intfr &= ~value;
        for (int i = 0; i < 7; i++)
            if (!(c->dma.intfr >> (4 * i) & 14))
                c->dma.intfr &= ~(GIF << (4 * i));
    } else if (reg < DMA_CHANNELS) {
        no_register(p, "the DMA controller", reg);
    } else if (which == DMA_CFGR) {
        write_cfgr(p, c, channel, value);
    } else if (c->dma.cfgr[channel] & D_EN) {
        nh_fault(p, "CNTR, PADDR or MADDR of DMA channel %d is written while it is enabled (RM 8.3.4)", channel + 1);
    } else if (which == DMA_CNTR) {
        c->dma.cntr[channel] = value & 0xffff;
    } else if (which == DMA_PADDR) {
        c->dma.paddr[channel] = value;
    } else if (which == DMA_MADDR) {
        c->dma.maddr[channel] = value;
    } else {
        no_register(p, "the DMA controller", reg);
    }
    dma_irqs(c);
    dma_look(c);
}
