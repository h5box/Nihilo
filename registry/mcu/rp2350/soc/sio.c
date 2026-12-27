/* sio.c - what belongs to the cores alone (DS 3.1): the pads by hand, and the timer of the RISC-V architecture,
 * which the Arm cores can use as well (DS 3.1.8). */

/* ----------------------------------------------------------------- MTIME */

enum { MTIME_CTRL = 0x1a4, MTIME = 0x1b0, MTIMEH = 0x1b4, MTIMECMP = 0x1b8, MTIMECMPH = 0x1bc };
#define MTIME_EN BIT(0)
#define MTIME_FULLSPEED BIT(1)

/* The interrupt is a level: it is there as long as the time has got to the value. */
static void mtime_tell(nh_part *p, chip *c) {
    uint32_t ctrl = c->sio.mtime_ctrl;
    counter_tick(c, &c->sio.mtime,
                 !(ctrl & MTIME_EN)       ? 0
                 : ctrl & MTIME_FULLSPEED ? c->clk.period[CLK_SYS]
                                          : ticker_period(c, TICK_RISCV));
    uint64_t end = (uint64_t)c->sio.compare[1] << 32 | c->sio.compare[0], now = counted(c, &c->sio.mtime);
    irq_line(p, c, IRQ_MTIMECMP, now >= end);
    wait_time(c, WAIT_MTIME, now >= end ? NH_NEVER : counted_at(&c->sio.mtime, end));
}

static void mtime_due(nh_part *p, chip *c, int n) {
    (void)n;
    mtime_tell(p, c);
}

static uint32_t mtime_read(nh_part *p, chip *c, uint32_t reg) {
    uint64_t now = counted(c, &c->sio.mtime);
    if (reg == MTIME || reg == MTIMEH) {
        counter_stays(p, c, &c->sio.mtime);
        return (uint32_t)(now >> (reg == MTIMEH ? 32 : 0));
    }
    stays(p, c, NEVER);
    return reg == MTIME_CTRL ? c->sio.mtime_ctrl : c->sio.compare[reg == MTIMECMPH];
}

static void mtime_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    uint64_t now = counted(c, &c->sio.mtime);
    if (reg == MTIME)
        counter_set(c, &c->sio.mtime, now >> 32 << 32 | value);
    else if (reg == MTIMEH)
        counter_set(c, &c->sio.mtime, (uint64_t)value << 32 | (uint32_t)now);
    else if (reg == MTIME_CTRL)
        c->sio.mtime_ctrl = value & 15;
    else
        c->sio.compare[reg == MTIMECMPH] = value;
    mtime_tell(p, c);
}

/* ------------------------------------------------------------- registers */

enum {
    SIO_CPUID = 0x000,
    GPIO_IN = 0x004,
    GPIO_HI_IN = 0x008,
    GPIO_OUT = 0x010, /* and for the upper pads, then _SET, _CLR and _XOR */
    GPIO_OE = 0x030,  /* likewise */
    FIFO_ST = 0x050,
    FIFO_WR = 0x054,
    FIFO_RD = 0x058,
    SPINLOCK_ST = 0x05c,
    INTERP0 = 0x080,
    SPINLOCK0 = 0x100,
    DOORBELL_OUT_SET = 0x180,
    DOORBELL_OUT_CLR = 0x184,
    DOORBELL_IN_SET = 0x188,
    DOORBELL_IN_CLR = 0x18c,
    PERI_NONSEC = 0x190,
    RISCV_SOFTIRQ = 0x1a0,
    TMDS_CTRL = 0x1c0,
};

/* DS 3.1.3 and 9.5 have two flip-flops between the pads and the core, whose two cycles are left out here. */
static void pads_move(chip *c) {
    (void)c;
}
static void pads_ask(nh_part *p, chip *c) {
    pads_irq(p, c);
}

static void sio_reset(nh_part *p, chip *c, int n) {
    (void)n;
    memset(&c->sio, 0, sizeof c->sio);
    c->sio.mtime_ctrl = 13;
    c->sio.compare[0] = c->sio.compare[1] = ~0u;
    mtime_tell(p, c);
    pads_out(p, c, BIT(PADS) - 1);
}

static void sio_clock(nh_part *p, chip *c, int n) {
    (void)n;
    mtime_tell(p, c);
}

static uint32_t sio_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    if (reg >= SPINLOCK0 && reg < DOORBELL_OUT_SET) { /* DS 3.1.4: reading takes it */
        uint32_t lock = BIT((reg - SPINLOCK0) / 4), had = c->sio.locks;
        c->sio.locks |= lock;
        return had & lock ? 0 : lock;
    }
    if (reg == MTIME_CTRL || (reg >= MTIME && reg <= MTIMECMPH))
        return mtime_read(p, c, reg);
    stays(p, c, NEVER);
    switch (reg) {
    case SIO_CPUID:
        return 0;
    case GPIO_IN:
        return c->io.seen;
    case GPIO_HI_IN: /* the pads of the flash and of USB, which nobody looks after here */
        nh_core_steady(p, 0);
        refuse(p, "SIO_GPIO_HI_IN");
        return 0;
    case GPIO_OUT:
    case GPIO_OUT + 4:
        return c->sio.out[reg >> 2 & 1];
    case GPIO_OE:
    case GPIO_OE + 4:
        return c->sio.oe[reg >> 2 & 1];
    case FIFO_ST:
        return 2 | c->sio.fifo; /* room for more, and nothing has come */
    case FIFO_RD:
        nh_core_steady(p, 0);
        c->sio.fifo |= BIT(3);
        irq_line(p, c, IRQ_SIO_FIFO, true);
        return 0;
    case SPINLOCK_ST:
        return c->sio.locks;
    case DOORBELL_IN_SET:
    case DOORBELL_IN_CLR:
        return c->sio.bells;
    case DOORBELL_OUT_SET:
    case DOORBELL_OUT_CLR:
    case PERI_NONSEC:
        return 0;
    case RISCV_SOFTIRQ:
        return c->sio.softirq;
    }
    if (reg > GPIO_OUT + 4 && reg < FIFO_ST)
        return 0;
    if (reg >= INTERP0 && reg < SPINLOCK0)
        refuse(p, "an interpolator of SIO");
    else if (reg >= TMDS_CTRL && reg < 0x1e8)
        refuse(p, "the TMDS encoder of SIO");
    else
        return no_register(p, "SIO", reg);
    nh_core_steady(p, 0);
    return 0;
}

static uint32_t sio_put(uint32_t old, uint32_t value, uint32_t which) {
    return which == 0 ? value : which == 1 ? old | value : which == 2 ? old & ~value : old ^ value;
}

static void sio_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n, (void)how;
    if (reg >= GPIO_OUT && reg < FIFO_ST) {
        uint32_t bank = reg >> 2 & 1, which = reg >> 3 & 3;
        /* OUT, OUT_SET, OUT_CLR and OUT_XOR lie 8 bytes from each other from 0x10 on, and OE likewise from 0x30. */
        which = (which + 2) & 3;
        uint32_t *word = reg < GPIO_OE ? &c->sio.out[bank] : &c->sio.oe[bank], was = *word;
        *word = sio_put(was, value, which);
        if (bank) {
            if (*word)
                refuse(p, "the pads of the flash and of USB as outputs (SIO_GPIO_HI_..)");
            return;
        }
        uint32_t changed = (was ^ *word) & (BIT(PADS) - 1);
        sio_shows(p, c, changed, word == c->sio.oe);
        for (; changed; changed &= changed - 1) {
            int pad = __builtin_ctz(changed);
            if (pad_signal(c, pad) == SIG_SIO)
                pad_out(p, c, pad);
        }
        return;
    }
    if (reg >= SPINLOCK0 && reg < DOORBELL_OUT_SET) {
        c->sio.locks &= ~BIT((reg - SPINLOCK0) / 4);
        return;
    }
    if (reg == MTIME_CTRL || (reg >= MTIME && reg <= MTIMECMPH)) {
        mtime_write(p, c, reg, value);
        return;
    }
    switch (reg) {
    case SIO_CPUID:
    case GPIO_IN:
    case GPIO_HI_IN:
    case SPINLOCK_ST:
        break;
    case FIFO_ST:
        c->sio.fifo &= ~value;
        irq_line(p, c, IRQ_SIO_FIFO, c->sio.fifo);
        break;
    case FIFO_WR:
    case DOORBELL_OUT_SET:
        refuse(p, "core 1, to which SIO_FIFO_WR and SIO_DOORBELL_OUT_SET speak,");
        break;
    case FIFO_RD:
    case DOORBELL_OUT_CLR:
        break;
    case DOORBELL_IN_SET:
        c->sio.bells |= value & 0xff;
        irq_line(p, c, IRQ_SIO_BELL, c->sio.bells);
        break;
    case DOORBELL_IN_CLR:
        c->sio.bells &= ~value;
        irq_line(p, c, IRQ_SIO_BELL, c->sio.bells);
        break;
    case PERI_NONSEC:
        if (value)
            refuse(p, "SIO_PERI_NONSEC");
        break;
    case RISCV_SOFTIRQ: /* bits 9:8 clear, 1:0 set (DS 3.1.8) */
        c->sio.softirq = (c->sio.softirq | (value & 3)) & ~(value >> 8 & 3);
        break;
    default:
        sio_read(p, c, n, reg);
    }
}

static const block_kind sio_kind = {.read = sio_read, .write = sio_write, .reset = sio_reset, .clock = sio_clock};
