/* dmamux.c - the multiplexer in front of the channels of DMA1 (RM 9.4 and 9.5.7 to 9.5.15), whose registers lie behind
 * theirs. Synchronizing and the generator of requests are refused. */

enum { MUX_SEL = 0x00, MUX_C1 = 0x04, MUX_C7 = 0x1c, MUX_G1 = 0x20, MUX_G4 = 0x2c, MUX_GCLR = 0x3c };
#define MUX_BITS (127u | BIT(9)) /* REQSEL; the events of EVTGEN are for what is refused here */

/* No document says what the channels hear while TBL_SEL is 0: here nothing, and that is told when one is enabled. */
static void dmamux_select(chip *c) {
    for (int i = 0; i < DMA_ALL; i++)
        c->dma.mux[i] = c->dma.table ? c->dma.chosen[i] : 0;
    dma_look(c);
}

static uint32_t dmamux_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u, value = 0;
    stays(p, c, NEVER);
    if (word == MUX_SEL)
        value = c->dma.table;
    else if (word <= MUX_C7)
        value = c->dma.chosen[(word - MUX_C1) / 4];
    else if (word > MUX_GCLR)
        no_register(p, "DMA1", reg + 0x100);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void dmamux_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    if (word == MUX_SEL) {
        c->dma.table = merged(c->dma.table, value, reg & 3, bytes) & 1;
        dmamux_select(c);
    } else if (word <= MUX_C7) {
        int channel = (int)(word - MUX_C1) / 4;
        value = merged(c->dma.chosen[channel], value, reg & 3, bytes);
        uint32_t from = value & 127;
        if (value & (BIT(8) | BIT(16)))
            refuse(p, "synchronizing DMA requests (SYNCEN and SYNCOVIEN in DMA_MUXCxCTRL)");
        if (from && from < 5)
            refuse(p, "the generator of DMA requests (DMA_MUXGxCTRL)");
        c->dma.chosen[channel] = value & MUX_BITS;
        dmamux_select(c);
    } else if (word >= MUX_G1 && word <= MUX_G4) {
        if (value)
            refuse(p, "the generator of DMA requests (DMA_MUXGxCTRL)");
    } else if (word > MUX_GCLR) {
        no_register(p, "DMA1", reg + 0x100);
    }
}

static void dmamux_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    memset(c->dma.chosen, 0, sizeof c->dma.chosen);
    c->dma.table = 0;
    dmamux_select(c);
}

static const block_kind dmamux_kind = {.read = dmamux_read, .write = dmamux_write, .reset = dmamux_reset};
