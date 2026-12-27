/* sio.c - what belongs to the cores alone (DS 2.3.1): the pads by hand, the locks, and the divider. */

enum {
    SIO_CPUID = 0x000,
    GPIO_IN = 0x004,
    GPIO_HI_IN = 0x008,
    GPIO_OUT = 0x010,    /* then _SET, _CLR and _XOR */
    GPIO_OE = 0x020,     /* likewise */
    GPIO_HI_OUT = 0x030, /* and both again for the pads of the flash */
    FIFO_ST = 0x050,
    FIFO_WR = 0x054,
    FIFO_RD = 0x058,
    SPINLOCK_ST = 0x05c,
    DIV_UDIVIDEND = 0x060,
    DIV_UDIVISOR = 0x064,
    DIV_SDIVIDEND = 0x068,
    DIV_SDIVISOR = 0x06c,
    DIV_QUOTIENT = 0x070,
    DIV_REMAINDER = 0x074,
    DIV_CSR = 0x078,
    INTERP0 = 0x080,
    SPINLOCK0 = 0x100,
    SIO_END = 0x180,
};

/* ----------------------------------------------------------- the divider */

/* DS 2.3.1.5: eight cycles, and in the ninth the results can be read. */
enum { DIVIDER_TAKES = 8 };

/* DS says nothing of a divisor of 0. Dividing step by step makes a quotient of all ones and leaves the dividend as the
 * rest, both with the sign that they get otherwise, and so a real one does it (quotient_7_by_0 and its like in
 * examples/truth/records/rp2040-silicon-b2.txt). */
static void divide(chip *c, bool is_signed) {
    uint32_t p = c->divider.dividend, q = c->divider.divisor;
    bool down = is_signed && p >> 31, other = is_signed && q >> 31;
    uint32_t a = down ? -p : p, b = other ? -q : q;
    uint32_t quotient = b ? a / b : ~0u, rest = b ? a % b : a;
    c->divider.quotient = down != other ? -quotient : quotient;
    c->divider.rest = down ? -rest : rest;
    c->divider.ready = c->cycle + 1 + DIVIDER_TAKES;
    c->divider.dirty = true;
}

/* A result that is not ready yet is whatever the steps so far have made of it, on which nobody can want to rely. */
static void divider_waits(nh_part *p, const chip *c) {
    if (c->cycle < c->divider.ready)
        nh_fault(p, "a result of the divider is read %u cycles after its start, but it takes %d (DS 2.3.1.5)",
                 (unsigned)(c->cycle + 1 + DIVIDER_TAKES - c->divider.ready), DIVIDER_TAKES);
}

static uint32_t divider_read(nh_part *p, chip *c, uint32_t reg) {
    switch (reg) {
    case DIV_UDIVIDEND:
    case DIV_SDIVIDEND:
        return c->divider.dividend;
    case DIV_UDIVISOR:
    case DIV_SDIVISOR:
        return c->divider.divisor;
    case DIV_QUOTIENT: /* reading it clears DIRTY */
        nh_core_steady(p, 0);
        divider_waits(p, c);
        c->divider.dirty = false;
        return c->divider.quotient;
    case DIV_REMAINDER:
        nh_core_steady(p, 0);
        divider_waits(p, c);
        return c->divider.rest;
    }
    bool ready = c->cycle >= c->divider.ready;
    nh_core_steady(p, 0);
    return (uint32_t)ready | (uint32_t)c->divider.dirty << 1;
}

static void divider_write(chip *c, uint32_t reg, uint32_t value) {
    switch (reg) {
    case DIV_UDIVIDEND:
    case DIV_SDIVIDEND:
        c->divider.dividend = value;
        break;
    case DIV_UDIVISOR:
    case DIV_SDIVISOR:
        c->divider.divisor = value;
        break;
    case DIV_QUOTIENT: /* of who puts back what an interrupt has disturbed */
    case DIV_REMAINDER:
        *(reg == DIV_QUOTIENT ? &c->divider.quotient : &c->divider.rest) = value;
        c->divider.ready = 0;
        c->divider.dirty = true;
        return;
    default:
        return;
    }
    divide(c, reg >= DIV_SDIVIDEND);
}

/* -------------------------------------------------- the pads as the core sees them */

/* Two flip-flops lie between a pad and GPIO_IN (DS 2.21, PROC_IN_SYNC_BYPASS), and one more finds the edge for an
 * interrupt. On a real one a level can be read in the third cycle after the write that makes it, in the first
 * without the flip-flops, and a core that sleeps goes on after 10, of which 4 are its own (rises_, edge_wakes in
 * examples/truth/records/rp2040-pins-silicon-b2.txt). */
enum { SYNCHRONISED = 2, PADS_ASK_AFTER = 3 };

static void pads_move(chip *c) {
    if (c->before[0].until == c->cycle)
        return; /* another pad in the same cycle */
    memmove(c->before + 1, c->before, sizeof c->before - sizeof *c->before);
    c->before[0].seen = c->io.seen;
    c->before[0].until = c->cycle;
}

static uint32_t pads_seen(nh_part *p, const chip *c) {
    uint32_t late = c->io.seen;
    for (int i = 0; i < 3 && c->cycle <= c->before[i].until + SYNCHRONISED; i++)
        late = c->before[i].seen;
    stays(p, c, late == c->io.seen ? NEVER : c->cycle + 1);
    uint32_t direct = c->syscfg.bypass[0];
    return overrides(c, (late & ~direct) | (c->io.seen & direct));
}

static void pads_ask(nh_part *p, chip *c) {
    (void)p;
    if (c->due[WAIT_PADS] == NEVER)
        wait_cycle(c, WAIT_PADS, c->cycle + PADS_ASK_AFTER);
}
static void pads_due(nh_part *p, chip *c, int n) {
    (void)n;
    pads_irq(p, c);
}

/* ------------------------------------------------------------- registers */

static void sio_reset(nh_part *p, chip *c, int n) {
    (void)n;
    memset(&c->sio, 0, sizeof c->sio);
    memset(&c->divider, 0, sizeof c->divider);
    pads_out(p, c, BIT(PADS) - 1);
}

static uint32_t sio_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    if (reg >= SPINLOCK0 && reg < SIO_END) { /* reading takes it */
        uint32_t lock = BIT((reg - SPINLOCK0) / 4), had = c->sio.locks;
        c->sio.locks |= lock;
        return had & lock ? 0 : lock;
    }
    if (reg >= DIV_UDIVIDEND && reg <= DIV_CSR)
        return divider_read(p, c, reg);
    if (reg == GPIO_IN)
        return pads_seen(p, c);
    stays(p, c, NEVER);
    if (reg >= GPIO_OUT && reg < FIFO_ST) { /* of the ways to write one only the first can be read */
        uint32_t bank = reg >= GPIO_HI_OUT;
        return reg & 12 ? 0 : (reg - GPIO_OUT) >> 4 & 1 ? c->sio.oe[bank] : c->sio.out[bank];
    }
    switch (reg) {
    case SIO_CPUID:
        return 0;
    case GPIO_HI_IN: /* the pads of the flash, which nobody looks after here */
        nh_core_steady(p, 0);
        refuse(p, "SIO_GPIO_HI_IN");
        return 0;
    case FIFO_ST:
        return 2 | c->sio.fifo; /* room for more, and nothing has come */
    case FIFO_RD:
        nh_core_steady(p, 0);
        c->sio.fifo |= BIT(3);
        irq_line(p, c, IRQ_SIO_PROC0, true);
        return 0;
    case SPINLOCK_ST:
        return c->sio.locks;
    }
    if (reg < INTERP0 || reg >= SPINLOCK0)
        return no_register(p, "SIO", reg);
    nh_core_steady(p, 0);
    refuse(p, "an interpolator of SIO");
    return 0;
}

static uint32_t sio_put(uint32_t old, uint32_t value, uint32_t which) {
    return which == 0 ? value : which == 1 ? old | value : which == 2 ? old & ~value : old ^ value;
}

static void sio_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n, (void)how;
    if (reg >= GPIO_OUT && reg < FIFO_ST) {
        uint32_t bank = reg >= GPIO_HI_OUT, *word = &((reg - GPIO_OUT) >> 4 & 1 ? c->sio.oe : c->sio.out)[bank];
        uint32_t was = *word;
        *word = sio_put(was, value, reg >> 2 & 3) & (bank ? 0x3f : BIT(PADS) - 1);
        if (bank) {
            if (*word)
                refuse(p, "the pads of the flash as outputs (SIO_GPIO_HI_..)");
            return;
        }
        sio_shows(p, c, was ^ *word, word == c->sio.oe);
        for (uint32_t changed = was ^ *word; changed; changed &= changed - 1) {
            int pad = __builtin_ctz(changed);
            if (pad_signal(c, pad) == SIG_SIO)
                pad_out(p, c, pad);
        }
        return;
    }
    if (reg >= SPINLOCK0 && reg < SIO_END) {
        c->sio.locks &= ~BIT((reg - SPINLOCK0) / 4);
        return;
    }
    if (reg >= DIV_UDIVIDEND && reg <= DIV_CSR) {
        divider_write(c, reg, value);
        return;
    }
    switch (reg) {
    case SIO_CPUID:
    case GPIO_IN:
    case GPIO_HI_IN:
    case SPINLOCK_ST:
    case FIFO_RD:
        break;
    case FIFO_ST: /* any value clears both flags, DS 2.3.1.4 */
        c->sio.fifo = 0;
        irq_line(p, c, IRQ_SIO_PROC0, false);
        break;
    case FIFO_WR:
        refuse(p, "core 1, to which SIO_FIFO_WR speaks,");
        break;
    default:
        sio_read(p, c, n, reg);
    }
}

static const block_kind sio_kind = {.read = sio_read, .write = sio_write, .reset = sio_reset};
