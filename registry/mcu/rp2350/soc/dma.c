/* dma.c - the DMA controller (DS 12.6) with its channels, four pacing timers and the sniffer.
 *
 * What the datasheet calls credits is looked up when it matters: a channel of a FIFO may move as long as there is room
 * or something to fetch. Only what happens once, the end of a period of PWM and the tick of a timer, is counted. A
 * channel without a request moves up to DMA_BUNCH items in one step, at the end of the time that they take. The memory
 * protection unit and the security of channels are left out: their registers can be read. */

enum {
    DMA_AL_STRIDE = 0x10,
    DMA_CH_STRIDE = 0x40,
    DMA_INTR = 0x400,
    DMA_DEBUG = 0x800,
};
/* CTRL */
#define DMA_EN BIT(0)
#define DMA_HIGH BIT(1)
#define DMA_QUIET BIT(DMA_QUIET_AT)
#define DMA_BSWAP BIT(DMA_QUIET_AT + 1)
#define DMA_SNIFF BIT(DMA_QUIET_AT + 2)
#define DMA_BUSY BIT(DMA_QUIET_AT + 3)
#define DMA_WRITE_ERROR BIT(29)
#define DMA_READ_ERROR BIT(30)
#define DMA_ERRORS (DMA_WRITE_ERROR | DMA_READ_ERROR)
#define DMA_CTRL_BITS (BIT(DMA_QUIET_AT + 3) - 1)
enum { SELF = 1, ENDLESS = 15 };

enum { DMA_BUNCH = 32, NOBODY = 0xff };
static uint32_t dma_takes(chip *c, const channel *h, uint32_t items); /* see dma_time.c */

static uint32_t dma_request(const channel *h) {
    return h->ctrl >> DMA_REQUEST_AT & 63;
}
static int dma_chains(const channel *h) {
    return h->ctrl >> DMA_CHAIN_AT & 15;
}

static bool dma_waits_for(const chip *c, uint32_t request) {
    for (uint32_t busy = c->dma.busy; busy; busy &= busy - 1)
        if (dma_request(&c->dma.channel[__builtin_ctz(busy)]) == request)
            return true;
    return false;
}

static void dma_pulse(chip *c, uint32_t request) {
    for (uint32_t busy = c->dma.busy; busy; busy &= busy - 1) {
        channel *h = &c->dma.channel[__builtin_ctz(busy)];
        if (dma_request(h) == request && h->credits < 63)
            h->credits++;
    }
}

/* DS 12.6.8.1: X / Y ticks in a cycle, one at most. How many there have been */
static uint64_t dma_ticks(const chip *c, int timer) {
    uint32_t x = c->dma.pace[timer] >> 16, y = c->dma.pace[timer] & 0xffff;
    uint64_t cycles = c->cycle - c->dma.paced_since[timer];
    return !x || !y ? 0 : x >= y ? cycles : cycles / y * x + cycles % y * x / y;
}
/* The cycle in which there will have been `ticks` */
static uint64_t dma_tick_at(const chip *c, int timer, uint64_t ticks) {
    uint64_t x = c->dma.pace[timer] >> 16, y = c->dma.pace[timer] & 0xffff;
    if (!x || !y)
        return NEVER;
    return c->dma.paced_since[timer] + (x >= y ? ticks : ticks / x * y + (ticks % x * y + x - 1) / x);
}
static void dma_count_ticks(chip *c) {
    for (uint32_t busy = c->dma.busy; busy; busy &= busy - 1) {
        channel *h = &c->dma.channel[__builtin_ctz(busy)];
        uint32_t timer = dma_request(h) - DREQ_TIMER0;
        if (timer >= 4)
            continue;
        uint64_t ticks = dma_ticks(c, (int)timer), more = ticks - h->ticks;
        h->credits = (uint8_t)(h->credits + more > 63 ? 63 : h->credits + more);
        h->ticks = ticks;
    }
}

/* How many items the peripheral behind a request has or takes */
static uint32_t dma_credits(const chip *c, const channel *h) {
    uint32_t request = dma_request(h);
    if (request == DREQ_ALWAYS)
        return 63;
    if (request < DREQ_PIO_END)
        return pio_credits(c, request);
    if (request >= DREQ_SPI0_TX && request < DREQ_UART0_TX) {
        const spi *s = &c->spi[(request - DREQ_SPI0_TX) / 2];
        return request % 2 ? (s->dma & 1 ? s->rx.filled : 0) : s->dma & 2 ? SPI_DEEP - s->tx.filled : 0;
    }
    if (request >= DREQ_UART0_TX && request < DREQ_UART0_TX + 2 * UARTS) {
        const uart *u = &c->uart[(request - DREQ_UART0_TX) / 2];
        bool deaf = u->dma & 4 && u->raw & u->imsc & (INT_FE | INT_FE << 1 | INT_FE << 2 | INT_OE);
        return request % 2 ? (u->dma & 1 && !deaf ? u->rx.filled : 0) : u->dma & 2 ? fifo_size(u) - u->tx.filled : 0;
    }
    if (request >= DREQ_I2C0_TX && request < DREQ_ADC) {
        const i2c *s = &c->i2c[(request - DREQ_I2C0_TX) / 2];
        if (request % 2)
            return s->dma & 1 ? s->rx.filled : 0;
        return s->dma & 2 && s->enable & EN_ON && !(s->raw & IC_TX_ABRT) ? I2C_DEEP - s->tx.filled : 0;
    }
    if (request == DREQ_ADC)
        return c->adc.fcs & FCS_DREQ && c->adc.filled >= adc_threshold(&c->adc) ? c->adc.filled : 0;
    return h->credits;
}

static void dma_irqs(nh_part *p, chip *c) {
    for (int i = 0; i < DMA_LINES; i++)
        irq_line(p, c, IRQ_DMA_0 + i, (c->dma.raw & c->dma.inte[i]) | c->dma.intf[i]);
}

/* The channel whose turn it is: DS table 1259, HIGH_PRIORITY, otherwise one after the other. After a round of those
 * with priority one of the others comes; that is only felt when the controller has no cycle left and is left out. */
static int dma_choice(const chip *c) {
    int best = NOBODY;
    for (int k = 1; k <= CHANNELS; k++) {
        int i = (c->dma.last + k) % CHANNELS;
        const channel *h = &c->dma.channel[i];
        if (!(c->dma.busy >> i & 1) || !(h->ctrl & DMA_EN) || !dma_credits(c, h))
            continue;
        if (h->ctrl & DMA_HIGH)
            return i;
        best = best == NOBODY ? i : best;
    }
    return best;
}

/* Another channel would go on just as well as the one whose turn it is: they take turns, item by item. */
static bool dma_is_shared(const chip *c, int now) {
    for (uint32_t busy = c->dma.busy & ~BIT(now); busy; busy &= busy - 1) {
        const channel *h = &c->dma.channel[__builtin_ctz(busy)];
        if (h->ctrl & DMA_EN && !(~h->ctrl & c->dma.channel[now].ctrl & DMA_HIGH) && dma_credits(c, h))
            return true;
    }
    return false;
}

/* Something may have to be moved. */
static void dma_look(chip *c) {
    if (c->dma.now != NOBODY)
        return;
    dma_count_ticks(c);
    int i = dma_choice(c);
    if (i == NOBODY) {
        uint64_t next = NEVER;
        for (uint32_t busy = c->dma.busy; busy; busy &= busy - 1) {
            const channel *h = &c->dma.channel[__builtin_ctz(busy)];
            uint32_t timer = dma_request(h) - DREQ_TIMER0;
            uint64_t at = timer < 4 && h->ctrl & DMA_EN ? dma_tick_at(c, (int)timer, h->ticks + 1) : NEVER;
            next = at < next ? at : next;
        }
        wait_cycle(c, WAIT_DMA, next);
        return;
    }
    const channel *h = &c->dma.channel[i];
    c->dma.now = (uint8_t)i;
    c->dma.bunch = (uint8_t)(dma_request(h) != DREQ_ALWAYS || dma_is_shared(c, i) ? 1
                             : h->mode != ENDLESS && h->left < DMA_BUNCH          ? h->left
                                                                                  : DMA_BUNCH);
    wait_cycle(c, WAIT_DMA, c->cycle + dma_takes(c, h, c->dma.bunch));
}

/* ----------------------------------------------------------------- one item */

/* DS 12.6.7: what is there for the controller, which has no way to SIO. Complains about what nobody can want. */
static bool dma_reaches(nh_part *p, chip *c, uint32_t addr, uint32_t bytes, bool write, int *block) {
    *block = -1;
    if (addr - RAM_BASE <= RAM_BYTES - bytes || (!write && addr - FLASH_BASE <= FLASH_BYTES - bytes))
        return true;
    if (addr < 0x8000 && !write) {
        refuse(p, "the ROM as something that the DMA reads");
        return false;
    }
    int n = block_at(addr);
    if (n < 0 || n == B_SIO) {
        nh_fault(p, "channel %d of the DMA %s 0x%08x, where there is nothing for it", c->dma.now,
                 write ? "writes to" : "reads", (unsigned)addr);
        return false;
    }
    if (!blocks[n].kind->read)
        refuse(p, blocks[n].name);
    else if (!block_on(c, n))
        nh_fault(p, "%s is used by channel %d of the DMA while it is held in reset (RESETS_RESET)", blocks[n].name,
                 c->dma.now);
    else
        *block = n;
    return *block >= 0;
}

static bool dma_fetch(nh_part *p, chip *c, uint32_t addr, uint32_t bytes, uint32_t *value) {
    int n;
    if (!dma_reaches(p, c, addr, bytes, false, &n))
        return false;
    *value = n >= 0 ? blocks[n].kind->read(p, c, blocks[n].n, addr & 0xffc) >> 8 * (addr & 3) & lanes((int)bytes)
                    : bus_read(p, c, addr, (int)bytes);
    return true;
}
static bool dma_store(nh_part *p, chip *c, uint32_t addr, uint32_t value, uint32_t bytes) {
    int n;
    if (!dma_reaches(p, c, addr, bytes, true, &n))
        return false;
    bus_write(p, c, addr, value, (int)bytes);
    return true;
}

/* DS table 1287. Bits go in from the top, those of a word that is to be taken in reverse from its bottom. */
static void dma_sniff(chip *c, uint32_t value, uint32_t bytes) {
    uint32_t ctrl = c->dma.sniff, calc = ctrl >> 5 & 15, sum = c->dma.sum, bits = 8 * bytes;
    if (ctrl & BIT(9))
        value = __builtin_bswap32(value) >> (32 - bits);
    if (calc == 15) {
        sum += value;
    } else if (calc == 14) {
        sum ^= (uint32_t)__builtin_parity(value);
    } else {
        uint32_t top = calc & 2 ? 15 : 31, with = calc & 2 ? 0x1021 : 0x04c11db7;
        for (uint32_t k = 0; k < bits; k++) {
            uint32_t bit = value >> (calc & 1 ? k : bits - 1 - k) & 1;
            sum = (sum >> top & 1) != bit ? sum << 1 ^ with : sum << 1;
        }
        sum &= calc & 2 ? 0xffff : 0xffffffff;
    }
    c->dma.sum = sum;
}
static uint32_t dma_sum(const chip *c) {
    uint32_t sum = c->dma.sum, turned = 0;
    for (int k = 0; k < 32; k++)
        turned |= (sum >> k & 1) << (31 - k);
    sum = c->dma.sniff & BIT(10) ? turned : sum;
    return c->dma.sniff & BIT(11) ? ~sum : sum;
}

/* The address after one item; `field` is the bit, or the pair of them, that says how it goes on. */
static uint32_t dma_step(const channel *h, uint32_t addr, int field, bool write) {
    static const int32_t steps[] = {0, 1, 2, -1};
    uint32_t next = addr + (uint32_t)steps[h->ctrl >> field & DMA_WAYS] * (1u << (h->ctrl >> 2 & 3));
    uint32_t ring = h->ctrl >> DMA_RING_AT & 15;
    if (!ring || (h->ctrl >> (DMA_RING_AT + 4) & 1) != write)
        return next;
    return (addr & ~(BIT(ring) - 1)) | (next & (BIT(ring) - 1));
}

static bool dma_moves(nh_part *p, chip *c, channel *h) {
    uint32_t bytes = 1u << (h->ctrl >> 2 & 3), value = 0;
    if (!dma_fetch(p, c, h->from, bytes, &value)) {
        h->errors |= DMA_READ_ERROR;
        return false;
    }
    if (h->ctrl & DMA_BSWAP)
        value = __builtin_bswap32(value) >> (32 - 8 * bytes);
    if (h->ctrl & DMA_SNIFF && c->dma.sniff & 1 && (c->dma.sniff >> 1 & 15) == c->dma.now)
        dma_sniff(c, value, bytes);
    uint32_t to = h->to;
    h->from = dma_step(h, h->from, 4, false);
    h->to = dma_step(h, h->to, DMA_TO_AT, true);
    if (h->mode != ENDLESS)
        h->left--;
    if (!dma_store(p, c, to, value, bytes)) {
        h->errors |= DMA_WRITE_ERROR;
        return false;
    }
    c->dma.last = c->dma.now;
    return true;
}

/* --------------------------------------------------------------- sequences */

/* DS 12.6.3 */
static void dma_start(nh_part *p, chip *c, int i) {
    channel *h = &c->dma.channel[i];
    if (!(h->ctrl & DMA_EN) || c->dma.busy >> i & 1 || h->errors)
        return;
    uint32_t size = h->ctrl >> 2 & 3, request = dma_request(h);
    if (size == 3) {
        nh_fault(p, "channel %d of the DMA is started with the reserved DATA_SIZE 3", i);
        return;
    }
    if ((h->from | h->to) & (BIT(size) - 1))
        nh_fault(p,
                 "the addresses 0x%08x and 0x%08x of channel %d of the DMA do not fit items of %u bytes (DS "
                 "12.6.2.1.1)",
                 (unsigned)h->from, (unsigned)h->to, i, 1u << size);
    if (request > DREQ_ADC && request < DREQ_TIMER0)
        refuse(p, "the peripheral behind a request that a channel of the DMA waits for (TREQ_SEL)");
    if (request < DREQ_TIMER0 && dma_waits_for(c, request))
        nh_fault(p, "channel %d of the DMA waits for the request %u like another one: neither gets all (DS 12.6.4.2)",
                 i, (unsigned)request);
    if (request >= DREQ_PWM_WRAP0 && request < DREQ_I2C0_TX)
        slice_looks(p, c, (int)(request - DREQ_PWM_WRAP0));
    h->mode = (uint8_t)(DMA_MODES ? h->count >> 28 : 0);
    h->left = DMA_MODES ? h->count & 0xfffffff : h->count;
    h->credits = 0;
    if (request >= DREQ_TIMER0 && request < DREQ_ALWAYS)
        h->ticks = dma_ticks(c, (int)(request - DREQ_TIMER0));
    if (h->mode != ENDLESS && h->mode > SELF)
        nh_fault(p, "channel %d of the DMA is started with the reserved MODE %u in TRANS_COUNT", i, h->mode);
    if (!h->left && h->mode != ENDLESS) {
        if (dma_chains(h) != i || h->mode == SELF)
            nh_fault(p,
                     "channel %d of the DMA is started with TRANS_COUNT = 0 and is to start another one: whether "
                     "that happens is left to chance (" DMA_EMPTY_CHAINS ")",
                     i);
        if (!(h->ctrl & DMA_QUIET))
            c->dma.raw |= BIT(i);
        return;
    }
    c->dma.busy |= BIT(i);
    if (request < DREQ_PIO_END) {
        pio_look(p, c);
        pio_plan(c);
    }
    if (request >= DREQ_PWM_WRAP0 && request < DREQ_I2C0_TX)
        slice_looks(p, c, (int)(request - DREQ_PWM_WRAP0));
}

static void dma_ends(nh_part *p, chip *c, int i) {
    channel *h = &c->dma.channel[i];
    c->dma.busy &= ~BIT(i);
    if (h->errors) {
        c->dma.raw |= BIT(i);
        return;
    }
    if (!(h->ctrl & DMA_QUIET))
        c->dma.raw |= BIT(i);
    if (h->mode == SELF)
        dma_start(p, c, i);
    if (dma_chains(h) != i)
        dma_start(p, c, dma_chains(h));
}

static void dma_due(nh_part *p, chip *c, int n) {
    (void)n;
    int i = c->dma.now;
    if (i != NOBODY) {
        channel *h = &c->dma.channel[i];
        dma_count_ticks(c);
        for (int k = c->dma.bunch; k && c->dma.busy >> i & 1 && h->ctrl & DMA_EN && dma_credits(c, h); k--) {
            if (h->credits)
                h->credits--;
            if (!dma_moves(p, c, h) || (!h->left && h->mode != ENDLESS))
                dma_ends(p, c, i);
        }
        c->dma.now = NOBODY;
        c->dma.until = c->cycle;
        dma_irqs(p, c);
    }
    c->replan = true; /* plan() looks what comes next */
}

/* -------------------------------------------------------------- registers */

static void dma_reset(nh_part *p, chip *c, int n) {
    (void)n;
    memset(&c->dma, 0, sizeof c->dma);
    c->dma.now = NOBODY;
    for (int i = 0; i < 4; i++)
        c->dma.paced_since[i] = c->cycle;
    wait_cycle(c, WAIT_DMA, NEVER);
    dma_irqs(p, c);
}

/* DS table 1253: which of the four registers stands where in each of the four aliases */
enum { DMA_FROM, DMA_TO, DMA_COUNT, DMA_CTRL };
static int dma_alias(uint32_t reg) {
    static const uint8_t order[4][4] = {{DMA_FROM, DMA_TO, DMA_COUNT, DMA_CTRL},
                                        {DMA_CTRL, DMA_FROM, DMA_TO, DMA_COUNT},
                                        {DMA_CTRL, DMA_COUNT, DMA_FROM, DMA_TO},
                                        {DMA_CTRL, DMA_TO, DMA_COUNT, DMA_FROM}};
    return order[reg / 16 % 4][reg / 4 % 4];
}

static uint32_t channel_word(const chip *c, int i, int what) {
    const channel *h = &c->dma.channel[i];
    switch (what) {
    case DMA_FROM:
        return h->from;
    case DMA_TO:
        return h->to;
    case DMA_COUNT:
        return (uint32_t)h->mode << 28 | h->left;
    }
    return h->ctrl | h->errors | (h->errors ? BIT(31) : 0) | (c->dma.busy >> i & 1 ? DMA_BUSY : 0);
}

static uint32_t dma_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    uint32_t i = reg / DMA_CH_STRIDE % CHANNELS, k = reg / 16 % 4;
    dma_count_ticks(c);
    if (reg < DMA_DEBUG || reg % DMA_CH_STRIDE)
        stays(p, c, NEVER);
    if (reg < DMA_INTR)
        return channel_word(c, (int)i, dma_alias(reg));
    if (reg < DMA_TIMER0) {
        switch (reg / 4 % 4) {
        case 0:
            return k ? no_register(p, "DMA", reg) : c->dma.raw;
        case 1:
            return c->dma.inte[k];
        case 2:
            return c->dma.intf[k];
        }
        return (c->dma.raw & c->dma.inte[k]) | c->dma.intf[k];
    }
    if (reg < DMA_TRIGGER)
        return c->dma.pace[reg / 4 % 4];
    switch (reg) {
    case DMA_TRIGGER:
    case DMA_LEVELS:
    case DMA_ABORT:
        return 0;
    case DMA_SNIFF_CTRL:
        return c->dma.sniff;
    case DMA_SNIFF_DATA:
        return dma_sum(c);
    case DMA_N_CHANNELS:
        return CHANNELS;
    }
    if (within(reg, DMA_SECCFG, DMA_SECCFG_IRQ0))
        return 3 | (c->dma.locked >> (reg - DMA_SECCFG) / 4 & 1) << 2;
    if (within(reg, DMA_SECCFG_IRQ0, DMA_SECCFG_MISC))
        return 3;
    if (reg == DMA_SECCFG_MISC)
        return 0x3ff;
    if (within(reg, DMA_MPU, DMA_MPU_END))
        return 0;
    if (reg >= DMA_DEBUG && reg < DMA_DEBUG + CHANNELS * DMA_CH_STRIDE && reg % DMA_CH_STRIDE < 8)
        return reg & 4 ? c->dma.channel[i].count : dma_credits(c, &c->dma.channel[i]);
    return no_register(p, "DMA", reg);
}

static void channel_write(nh_part *p, chip *c, uint32_t reg, uint32_t value, how how) {
    int i = (int)(reg / DMA_CH_STRIDE), what = dma_alias(reg);
    channel *h = &c->dma.channel[i];
    uint32_t was = what == DMA_COUNT ? h->count : channel_word(c, i, what), next = put(was, value, how);
    c->dma.locked |= BIT(i);
    if (what == DMA_FROM) {
        h->from = next;
    } else if (what == DMA_TO) {
        h->to = next;
    } else if (what == DMA_COUNT) {
        h->count = next;
    } else {
        h->errors &= ~(how == PUT || how == SET ? value : 0);
        h->ctrl = next & DMA_CTRL_BITS;
    }
    if (reg % 16 != 12)
        return;
    if (next)
        dma_start(p, c, i);
    else if (h->ctrl & DMA_QUIET) /* DS 12.6.3.3 */
        c->dma.raw |= BIT(i);
}

static void dma_aborts(nh_part *p, chip *c, uint32_t which) {
    for (uint32_t busy = c->dma.busy & which; busy; busy &= busy - 1) {
        int i = __builtin_ctz(busy);
        channel *h = &c->dma.channel[i];
        if (DMA_ABORT_CHAINS && h->ctrl & DMA_EN && dma_chains(h) != i)
            nh_fault(p,
                     "channel %d of the DMA is aborted while EN is 1 and CHAIN_TO names another one, which may start "
                     "then (erratum RP2350-E5)",
                     i);
        h->left = 0;
        c->dma.busy &= ~BIT(i);
    }
}

static void dma_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    uint32_t k = reg / 16 % 4;
    dma_count_ticks(c);
    if (reg < DMA_INTR) {
        channel_write(p, c, reg, value, how);
    } else if (reg < DMA_TIMER0 && (reg / 4 % 4 || !k)) {
        uint32_t *word = reg / 4 % 4 == 1 ? &c->dma.inte[k] : &c->dma.intf[k];
        if (reg / 4 % 4 == 0 || reg / 4 % 4 == 3)
            c->dma.raw &= ~value;
        else
            *word = put(*word, value, how) & (BIT(CHANNELS) - 1);
    } else if (reg >= DMA_TIMER0 && reg < DMA_TRIGGER) {
        int timer = (int)(reg / 4 % 4);
        c->dma.pace[timer] = put(c->dma.pace[timer], value, how);
        c->dma.paced_since[timer] = c->cycle;
        for (int i = 0; i < CHANNELS; i++)
            if (dma_request(&c->dma.channel[i]) == DREQ_TIMER0 + (uint32_t)timer)
                c->dma.channel[i].ticks = 0;
    } else if (reg == DMA_TRIGGER) {
        for (int i = 0; i < CHANNELS; i++)
            if (value >> i & 1)
                dma_start(p, c, i);
    } else if (reg == DMA_SNIFF_CTRL) {
        c->dma.sniff = put(c->dma.sniff, value, how) & 0xfff;
        uint32_t calc = c->dma.sniff >> 5 & 15;
        if (c->dma.sniff & 1 && calc > 3 && calc < 14)
            nh_fault(p, "the sniffer of the DMA is switched on with the reserved CALC %u", (unsigned)calc);
    } else if (reg == DMA_SNIFF_DATA) {
        c->dma.sum = put(c->dma.sum, value, how);
    } else if (reg == DMA_ABORT) {
        dma_aborts(p, c, value);
    } else if (reg >= DMA_DEBUG && reg < DMA_DEBUG + CHANNELS * DMA_CH_STRIDE && reg % DMA_CH_STRIDE == 0) {
        c->dma.channel[(reg - DMA_DEBUG) / DMA_CH_STRIDE].credits = 0;
    } else if (within(reg, DMA_SECCFG, DMA_MPU_END)) {
        if (put(dma_read(p, c, n, reg), value, how) != dma_read(p, c, n, reg))
            refuse(p, "the security of the DMA (SECCFG_*, MPU_*)");
    } else {
        dma_read(p, c, n, reg); /* for its complaint */
    }
    dma_irqs(p, c); /* and plan() looks what is to be moved */
}

static const block_kind dma_kind = {.read = dma_read, .write = dma_write, .reset = dma_reset};
