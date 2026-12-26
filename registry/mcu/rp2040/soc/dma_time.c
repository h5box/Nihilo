/* dma_time.c - what the items take that a channel of the DMA moves: DS 2.5, and to a cycle as a real one has told
 * (dma_asleep_ in examples/truth/records/rp2040-exact-silicon-b2.txt).
 *
 * Reads and writes go two different ways, one of each in a cycle. An item is written in the second cycle after its
 * read has begun. A read that finds its bank of the RAM taken by a write waits for it, whatever block it belongs to;
 * what is behind the bridge to the APB takes 3 cycles for a read and 4 for a write, and the memory of the USB
 * controller 2 for a read. What the core does at the same bank meanwhile costs the DMA more on a chip; that is left
 * out. */

enum { NO_BANK = 0xff, DMA_IDLE_FOR = 2 };

/* DS 2.6.2: the first four by the word, then two of 4 KiB; the second address of the four has them one after another.
 */
static uint8_t dma_bank(uint32_t addr) {
    uint32_t at = addr - RAM_BASE;
    return at < 0x40000 ? (uint8_t)(at >> 2 & 3) : at < RAM_BYTES ? (uint8_t)(4 + (at >> 12 & 1)) : NO_BANK;
}

static uint32_t dma_reads(const chip *c, uint32_t addr, uint32_t size) {
    if (addr - FLASH_BASE < FLASH_BYTES) /* ASSUMPTION: none of it is in the cache */
        return addr & 3 && size < 2 ? 1 : c->ssi.fill;
    return addr >> 28 == 4 ? 3 : addr - 0x50100000u < 0x1000 ? 2 : 1;
}

/* From now on to the end of the last write */
static uint32_t dma_takes(chip *c, const channel *h, uint32_t items) {
    if (c->cycle > c->dma.until) { /* nothing is under way */
        c->dma.reads = c->cycle + DMA_IDLE_FOR;
        c->dma.writes = 0;
    }
    uint32_t from = h->from, to = h->to, size = h->ctrl >> 2 & 3;
    for (uint32_t i = 0; i < items; i++) {
        uint8_t bank = dma_bank(from);
        while (bank != NO_BANK && c->dma.wrote_at[c->dma.reads % 8] == c->dma.reads &&
               c->dma.wrote_to[c->dma.reads % 8] == bank)
            c->dma.reads++;
        if (from >> 28 == 4 && c->dma.reads < c->dma.bridge)
            c->dma.reads = c->dma.bridge;
        uint32_t reads = dma_reads(c, from, size);
        uint64_t write = c->dma.reads + reads + 1;
        write = write < c->dma.writes ? c->dma.writes : write;
        c->dma.wrote_at[write % 8] = write;
        c->dma.wrote_to[write % 8] = dma_bank(to);
        c->dma.last_write = write;
        c->dma.writes = write + (to >> 28 == 4 ? 4 : 1);
        if (to >> 28 == 4)
            c->dma.bridge = write + 3; /* its last cycle is the first of the next read */
        /* Not further ahead of the writes than it has room for what was read */
        uint64_t next = c->dma.reads + reads;
        c->dma.reads = next + 3 < write ? write - 3 : next;
        from = dma_step(h, from, 4, false);
        to = dma_step(h, to, DMA_TO_AT, true);
    }
    return (uint32_t)(c->dma.last_write - c->cycle);
}
