/* time.c - what counts: the counter that others are built from, TIMER0 and TIMER1 (DS 12.8), the watchdog
 * (DS 12.9) and the timer of the RISC-V architecture, which the Arm cores can use as well (DS 3.1.8). */

static uint64_t counted(const chip *c, const counter *k) {
    nh_time gone = c->now - k->since;
    /* gone * 1000 / tick, without an overflow */
    return !k->tick ? k->held : k->held + gone / k->tick * 1000 + gone % k->tick * 1000 / k->tick;
}

/* When it will have got to `value`, which lies ahead */
static nh_time counted_at(const counter *k, uint64_t value) {
    uint64_t left = value - k->held;
    if (!k->tick || left > NEVER / 2 / k->tick)
        return NH_NEVER;
    return k->since + (left * k->tick + 999) / 1000;
}

static void counter_set(const chip *c, counter *k, uint64_t value) {
    k->held = value;
    k->since = c->now;
}

/* It goes on at another rate. The part of a tick that had gone by is lost. */
static void counter_tick(const chip *c, counter *k, uint64_t tick) {
    if (tick == k->tick)
        return;
    counter_set(c, k, counted(c, k));
    k->tick = tick;
}

/* Of a register that shows a counter: that holds until the next tick. */
static void counter_stays(nh_part *p, const chip *c, const counter *k) {
    stays_until(p, c, k->tick ? counted_at(k, counted(c, k) + 1) : NH_NEVER);
}

/* ------------------------------------------------------------- the timers */

enum {
    TIMEHW = 0x00,
    TIMELW = 0x04,
    TIMEHR = 0x08,
    TIMELR = 0x0c,
    ALARM0 = 0x10,
    ARMED = 0x20,
    TIMERAWH = 0x24,
    TIMERAWL = 0x28,
    DBGPAUSE = 0x2c,
    TIMER_PAUSE = 0x30,
    TIMER_LOCKED = 0x34,
    TIMER_SOURCE = 0x38,
    TIMER_INTR = 0x3c,
    TIMER_INTE = 0x40,
    TIMER_INTF = 0x44,
    TIMER_INTS = 0x48,
};

static uint64_t timer_tick(const chip *c, int n) {
    const timer *t = &c->timer[n];
    if (!block_on(c, B_TIMER0 + n) || t->paused)
        return 0;
    return t->source ? c->clk.period[CLK_SYS] : ticker_period(c, TICK_TIMER0 + n);
}

/* An alarm fires when it equals the lower half of the time (DS 12.8.3), so it lies ahead always. */
static nh_time alarm_at(const chip *c, const timer *t, int alarm) {
    uint64_t now = counted(c, &t->time);
    uint32_t left = t->alarm[alarm] - (uint32_t)now;
    return counted_at(&t->time, now + (left ? left : 1ull << 32));
}

static void timer_tell(nh_part *p, chip *c, int n) {
    const timer *t = &c->timer[n];
    uint32_t asks = (t->raw | t->force) & (t->enable | t->force);
    nh_time first = NH_NEVER;
    for (int i = 0; i < 4; i++) {
        irq_line(p, c, IRQ_TIMER0_0 + 4 * n + i, asks >> i & 1);
        nh_time at = t->armed >> i & 1 ? alarm_at(c, t, i) : NH_NEVER;
        first = at < first ? at : first;
    }
    wait_time(c, WAIT_TIMER0 + n, first);
}

static void timer_due(nh_part *p, chip *c, int n) {
    timer *t = &c->timer[n];
    uint32_t now = (uint32_t)counted(c, &t->time);
    for (int i = 0; i < 4; i++)
        if ((t->armed >> i & 1) && t->alarm[i] == now) {
            t->armed &= ~BIT(i);
            t->raw |= BIT(i);
        }
    timer_tell(p, c, n);
}

static void timer_reset(nh_part *p, chip *c, int n) {
    c->timer[n] = (timer){0};
    timer_tell(p, c, n);
}

static void timer_clock(nh_part *p, chip *c, int n) {
    counter_tick(c, &c->timer[n].time, timer_tick(c, n));
    timer_tell(p, c, n);
}

static uint32_t timer_read(nh_part *p, chip *c, int n, uint32_t reg) {
    timer *t = &c->timer[n];
    uint64_t now = counted(c, &t->time);
    if (reg == TIMELR) { /* DS 12.8.2: keeps the upper half for whoever reads that next */
        t->high = (uint32_t)(now >> 32);
        return (uint32_t)now;
    }
    if (reg == TIMERAWL || reg == TIMERAWH) {
        counter_stays(p, c, &t->time);
        return (uint32_t)(now >> (reg == TIMERAWH ? 32 : 0));
    }
    stays(p, c, NEVER);
    if (reg >= ALARM0 && reg < ARMED)
        return t->alarm[(reg - ALARM0) / 4];
    switch (reg) {
    case TIMEHW:
    case TIMELW:
        return 0;
    case TIMEHR:
        return t->high;
    case ARMED:
        return t->armed;
    case DBGPAUSE:
        return 7;
    case TIMER_PAUSE:
        return t->paused;
    case TIMER_LOCKED:
        return t->locked;
    case TIMER_SOURCE:
        return t->source;
    case TIMER_INTR:
        return t->raw;
    case TIMER_INTE:
        return t->enable;
    case TIMER_INTF:
        return t->force;
    case TIMER_INTS:
        return (t->raw & t->enable) | t->force;
    }
    return no_register(p, "TIMER", reg);
}

static void timer_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    timer *t = &c->timer[n];
    if (t->locked) {
        nh_fault(p, "TIMER%d is written after TIMER%d_LOCKED was set, which has no effect (DS 12.8.5)", n, n);
        return;
    }
    if (reg >= ALARM0 && reg < ARMED) {
        uint32_t i = (reg - ALARM0) / 4;
        t->alarm[i] = put(t->alarm[i], value, how);
        t->armed |= BIT(i);
    } else if (reg == TIMELW) {
        t->low = put(0, value, how);
    } else if (reg == TIMEHW) {
        counter_set(c, &t->time, (uint64_t)put(0, value, how) << 32 | t->low);
    } else if (reg == ARMED) {
        t->armed &= ~value;
    } else if (reg == TIMER_PAUSE) {
        t->paused = put(t->paused, value, how) & 1;
    } else if (reg == TIMER_LOCKED) {
        t->locked = put(0, value, how) & 1;
    } else if (reg == TIMER_SOURCE) {
        t->source = put(t->source, value, how) & 1;
    } else if (reg == TIMER_INTR) {
        t->raw &= ~value;
    } else if (reg == TIMER_INTE) {
        t->enable = put(t->enable, value, how) & 15;
    } else if (reg == TIMER_INTF) {
        t->force = put(t->force, value, how) & 15;
    } else if (reg != DBGPAUSE) { /* what stands still while a debugger halts a core: there is none */
        no_register(p, "TIMER", reg);
    }
    timer_clock(p, c, n);
}

static const block_kind timer_kind = {
    .read = timer_read, .write = timer_write, .reset = timer_reset, .clock = timer_clock};

/* ----------------------------------------------------------- the watchdog */

enum { DOG_CTRL = 0x00, DOG_LOAD = 0x04, DOG_REASON = 0x08, DOG_SCRATCH0 = 0x0c, DOG_SCRATCH7 = 0x28 };
#define DOG_TRIGGER BIT(31)
#define DOG_ENABLE BIT(30)
#define REASON_TIMER BIT(0)
#define REASON_FORCE BIT(1)

static uint32_t dog_left(const chip *c) {
    uint64_t gone = counted(c, &c->dog.gone);
    return gone < c->dog.load ? c->dog.load - (uint32_t)gone : 0;
}

static void dog_plan(chip *c) {
    counter_tick(c, &c->dog.gone, c->dog.ctrl & DOG_ENABLE ? ticker_period(c, TICK_WATCHDOG) : 0);
    wait_time(c, WAIT_WATCHDOG, c->dog.gone.tick ? counted_at(&c->dog.gone, c->dog.load) : NH_NEVER);
}

static void watchdog_due(nh_part *p, chip *c, int n) {
    (void)n;
    c->dog.ctrl &= ~DOG_ENABLE;
    watchdog_bites(p, c, REASON_TIMER);
}

static void dog_reset(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    c->dog.ctrl = 7u << 24;
}

static void dog_clock(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    dog_plan(c);
}

static uint32_t dog_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    if (reg == DOG_CTRL) {
        counter_stays(p, c, &c->dog.gone);
        return c->dog.ctrl | dog_left(c);
    }
    stays(p, c, NEVER);
    if (reg == DOG_LOAD)
        return 0;
    if (reg == DOG_REASON)
        return c->kept.reason;
    if (reg >= DOG_SCRATCH0 && reg <= DOG_SCRATCH7)
        return c->kept.scratch[(reg - DOG_SCRATCH0) / 4];
    return no_register(p, "WATCHDOG", reg);
}

static void dog_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    if (reg == DOG_CTRL) {
        uint32_t was = c->dog.ctrl;
        /* A bit that goes by itself cannot be cleared by writing it, so CLEAR does not set it off. */
        bool trigger = how != CLEAR && (value & DOG_TRIGGER);
        c->dog.ctrl = put(was, value, how) & (DOG_ENABLE | 7u << 24);
        c->core.cpu.watched |= (c->dog.ctrl & DOG_ENABLE) != 0;
        if ((c->dog.ctrl & ~was & DOG_ENABLE) && !ticker_period(c, TICK_WATCHDOG))
            nh_fault(p, "the watchdog is switched on while its ticks are off (TICKS_WATCHDOG_CTRL): it never bites");
        dog_plan(c);
        if (trigger)
            watchdog_bites(p, c, REASON_FORCE);
    } else if (reg == DOG_LOAD) {
        c->dog.load = put(0, value, how) & 0xffffff;
        counter_set(c, &c->dog.gone, 0);
        dog_plan(c);
    } else if (reg >= DOG_SCRATCH0 && reg <= DOG_SCRATCH7) {
        uint32_t *word = &c->kept.scratch[(reg - DOG_SCRATCH0) / 4];
        *word = put(*word, value, how);
    } else if (reg != DOG_REASON) {
        no_register(p, "WATCHDOG", reg);
    }
}

static const block_kind dog_kind = {.read = dog_read, .write = dog_write, .reset = dog_reset, .clock = dog_clock};

/* ---------------------------------------------------- MTIME, part of SIO */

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
