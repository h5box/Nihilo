/* dma.c - GDMA between memory and I2S (TRM chapter 2), by lists of descriptors in RAM.
 *
 * Refused are transfers from memory to memory, the FIFO by hand, lists that are made longer while they run, and
 * every peripheral but I2S. Priorities have no effect, for nothing here is late: a word is moved in no time, and
 * the FIFO of a channel, whose length the manual does not give, is left out. */

/* Offsets / 4 */
enum {
    DMA_RAW, /* 4 words for each channel */
    DMA_ST,
    DMA_ENA,
    DMA_CLR,
    DMA_IN = 0x70 / 4, /* 48 words for each channel */
    DMA_OUT = 0xd0 / 4,
    DMA_CONF0 = 0, /* in both of these */
    DMA_CONF1 = 0x04 / 4,
    DMA_LINK = 0x10 / 4,
    DMA_PERI = 0x30 / 4,
    DMA_EACH = 0xc0 / 4,
};
/* Interrupts */
#define DMA_IN_DONE BIT(0)
#define DMA_IN_SUC_EOF BIT(1)
#define DMA_OUT_DONE BIT(3)
#define DMA_OUT_EOF BIT(4)
#define DMA_IN_DSCR_ERR BIT(5)
#define DMA_OUT_DSCR_ERR BIT(6)
#define DMA_IN_DSCR_EMPTY BIT(7)
#define DMA_OUT_TOTAL_EOF BIT(8)
#define DMA_RST BIT(0) /* CONF0, either way */
#define DMA_OUT_AUTO_WRBACK BIT(2)
#define DMA_CHECK_OWNER BIT(12) /* CONF1 */
/* The first word of a descriptor */
#define DMA_OWNER BIT(31)
#define DMA_EOF BIT(30)

/* clang-format off */
#define DMA_CHANNEL(n) \
    {4 * n + DMA_RAW, 1, PLAIN, 0, 0, "GDMA_INT_RAW_CH" #n "_REG"}, \
    {4 * n + DMA_ST, 1, SHOWN, 0, 0, "GDMA_INT_ST_CH" #n "_REG"}, \
    {4 * n + DMA_ENA, 1, PLAIN, 0, 0x1fff, "GDMA_INT_ENA_CH" #n "_REG"}, \
    {4 * n + DMA_CLR, 1, ACTS, 0, 0x1fff, "GDMA_INT_CLR_CH" #n "_REG"}, \
    {DMA_IN + n * DMA_EACH + DMA_CONF0, 1, PLAIN, 0, 0x0d, "GDMA_IN_CONF0_CH" #n "_REG"}, \
    {DMA_IN + n * DMA_EACH + DMA_CONF1, 1, PLAIN, 0, DMA_CHECK_OWNER, "GDMA_IN_CONF1_CH" #n "_REG"}, \
    {DMA_IN + n * DMA_EACH + DMA_LINK, 1, PLAIN, 0x1100000, 0x6fffff, "GDMA_IN_LINK_CH" #n "_REG"}, \
    {DMA_IN + n * DMA_EACH + DMA_PERI, 1, PLAIN, 0x3f, 0x3f, "GDMA_IN_PERI_SEL_CH" #n "_REG"}, \
    {DMA_OUT + n * DMA_EACH + DMA_CONF0, 1, PLAIN, 8, 0x3d, "GDMA_OUT_CONF0_CH" #n "_REG"}, \
    {DMA_OUT + n * DMA_EACH + DMA_CONF1, 1, PLAIN, 0, DMA_CHECK_OWNER, "GDMA_OUT_CONF1_CH" #n "_REG"}, \
    {DMA_OUT + n * DMA_EACH + DMA_LINK, 1, PLAIN, 0x800000, 0x3fffff, "GDMA_OUT_LINK_CH" #n "_REG"}, \
    {DMA_OUT + n * DMA_EACH + DMA_PERI, 1, PLAIN, 0x3f, 0x3f, "GDMA_OUT_PERI_SEL_CH" #n "_REG"}
static const reg dma_regs[] = {DMA_CHANNEL(0), DMA_CHANNEL(1), DMA_CHANNEL(2)};
/* clang-format on */

static void dma_raise(chip *c, int n, uint32_t what) {
    c->dma.r[4 * n + DMA_RAW] |= what;
    source(c, SOURCE_DMA + n, c->dma.r[4 * n + DMA_RAW] & c->dma.r[4 * n + DMA_ENA]);
}

/* The registers of a channel, one way */
static uint32_t *dma_way_regs(chip *c, int n, bool out) {
    return c->dma.r + (out ? DMA_OUT : DMA_IN) + n * DMA_EACH;
}

/* TRM 2.4.7: 0x3FC80000 to 0x3FCDFFFF */
static uint8_t *dma_memory(chip *c, uint32_t addr, uint32_t bytes) {
    return addr - RAM_DATA <= RAM_BYTES - bytes ? c->ram + (addr - RAM_DATA) : NULL;
}

/* Takes the descriptor at `addr`, or stops. */
static void dma_load(nh_part *p, chip *c, int n, bool out, uint32_t addr) {
    dma_way *w = &c->dma.ways[n][out];
    const uint8_t *from = addr % 4 ? NULL : dma_memory(c, addr, 12);
    *w = (dma_way){.at = addr};
    if (from) {
        w->first = assemble(from, 4);
        w->buffer = assemble(from + 4, 4);
        w->next = assemble(from + 8, 4);
        w->size = out ? w->first >> 12 & 0xfff : w->first & 0xfff;
    }
    bool owned = !(dma_way_regs(c, n, out)[DMA_CONF1] & DMA_CHECK_OWNER) || w->first & DMA_OWNER;
    w->runs = from && w->size && owned && dma_memory(c, w->buffer, w->size);
    if (w->runs)
        return;
    nh_fault(p, "GDMA channel %d finds no good descriptor at 0x%08x (TRM 2.4.5)", n, (unsigned)addr);
    dma_raise(c, n, out ? DMA_OUT_DSCR_ERR : DMA_IN_DSCR_ERR);
}

static void dma_ends(nh_part *p, chip *c, int n, bool out, bool eof) {
    dma_way *w = &c->dma.ways[n][out];
    uint32_t first = w->first, what;
    uint8_t *to = dma_memory(c, w->at, 4);
    if (out) {
        what = DMA_OUT_DONE | (first & DMA_EOF ? DMA_OUT_EOF : 0) | (w->next ? 0 : DMA_OUT_TOTAL_EOF);
        if (dma_way_regs(c, n, out)[DMA_CONF0] & DMA_OUT_AUTO_WRBACK)
            first &= ~DMA_OWNER;
    } else {
        what = DMA_IN_DONE | (eof ? DMA_IN_SUC_EOF : 0);
        first = (first & 0xfff) | w->done << 12 | (eof ? DMA_EOF : 0);
    }
    for (int i = 0; i < 4; i++)
        to[i] = (uint8_t)(first >> 8 * i);
    if (w->next)
        dma_load(p, c, n, out, w->next);
    else
        w->runs = false;
    dma_raise(c, n, what);
}

/* The channel that serves this peripheral one way, or -1 */
static int dma_channel(chip *c, uint32_t peripheral, bool out) {
    for (int n = 0; n < DMA_CHANNELS; n++)
        if (c->dma.ways[n][out].runs && dma_way_regs(c, n, out)[DMA_PERI] == peripheral)
            return n;
    return -1;
}

/* The next word from memory. False if there is none. */
static bool dma_fetch(nh_part *p, chip *c, uint32_t peripheral, uint32_t *word) {
    *word = 0;
    for (int i = 0; i < 4; i++) {
        int n = dma_channel(c, peripheral, true);
        if (n < 0)
            return false;
        dma_way *w = &c->dma.ways[n][1];
        *word |= (uint32_t)*dma_memory(c, w->buffer + w->done, 1) << 8 * i;
        if (++w->done == w->size)
            dma_ends(p, c, n, true, false);
    }
    return true;
}

static void dma_store(nh_part *p, chip *c, uint32_t peripheral, uint32_t word, bool eof) {
    for (int i = 0; i < 4; i++) {
        int n = dma_channel(c, peripheral, false);
        if (n < 0) {
            for (n = 0; n < DMA_CHANNELS; n++)
                if (dma_way_regs(c, n, false)[DMA_PERI] == peripheral && c->dma.ways[n][0].at)
                    dma_raise(c, n, DMA_IN_DSCR_EMPTY);
            return;
        }
        dma_way *w = &c->dma.ways[n][0];
        *dma_memory(c, w->buffer + w->done, 1) = (uint8_t)(word >> 8 * i);
        if (++w->done == w->size || (eof && i == 3))
            dma_ends(p, c, n, false, eof && i == 3);
    }
}

static uint32_t dma_reads(const chip *c, uint32_t at) {
    return c->dma.r[at - DMA_ST + DMA_RAW] & c->dma.r[at - DMA_ST + DMA_ENA];
}

static void dma_wrote(nh_part *p, chip *c, uint32_t at, uint32_t value) {
    if (at < 4 * DMA_CHANNELS) {
        int n = (int)at / 4;
        if (at % 4 == DMA_CLR)
            c->dma.r[4 * n + DMA_RAW] &= ~value;
        dma_raise(c, n, 0);
        return;
    }
    int n = (int)((at - DMA_IN) / DMA_EACH);
    bool out = at >= DMA_OUT + (uint32_t)n * DMA_EACH;
    uint32_t which = (at - DMA_IN) % (DMA_OUT - DMA_IN), start = out ? BIT(21) : BIT(22), stop = start >> 1;
    dma_way *w = &c->dma.ways[n][out];
    if (which == DMA_CONF0 && value & DMA_RST)
        *w = (dma_way){0};
    if (which == DMA_PERI && value != DMA_FOR_I2S && value != 0x3f)
        refuse(p, "GDMA for another peripheral than I2S");
    if (which != DMA_LINK)
        return;
    c->dma.r[at] = value & ~(start | stop);
    if (value & stop)
        w->runs = false;
    if (value & start && dma_way_regs(c, n, out)[DMA_CONF0] & DMA_RST)
        nh_fault(p, "GDMA channel %d is started while it is held in reset (TRM 2.6)", n);
    else if (value & start)
        dma_load(p, c, n, out, 0x3fc00000 | (value & 0xfffff));
}

static void dma_reset(chip *c) {
    memset(c->dma.ways, 0, sizeof c->dma.ways);
    for (int n = 0; n < DMA_CHANNELS; n++)
        source(c, SOURCE_DMA + n, false);
}
