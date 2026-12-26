/* dma_time.c - what the items take that a channel of the DMA moves. */

/* DS 12.6.4.2: a transfer in each cycle. ESTIMATE: from the request to the end of the write 4 cycles go by. */
static uint32_t dma_takes(chip *c, const channel *h, uint32_t items) {
    (void)h;
    return items + (c->cycle > c->dma.until ? 3 : 0);
}
