/* dmamux.c - the multiplexer that brings the requests of the peripherals to the channels of the DMA (RM chapter 13) */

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
