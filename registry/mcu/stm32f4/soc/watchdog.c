/* watchdog.c - the independent watchdog (RM chapter 21), which counts periods of LSI, and the window
 * watchdog (RM chapter 22), which counts those of the bus.
 *
 * Left out: starting IWDG by an option byte. Its registers take their values over after five periods of
 * LSI, the longest that RM 21.4.4 gives. The manual does not say where the prescalers stand when a watchdog is
 * started: both begin to count with the write. */

/* The names of the STM32F4 and the chapters of its manual; a relative has its own. */
#ifndef SAY_IWDG
#define SAY_IWDG "IWDG"
#define SAY_WWDG "WWDG"
#define SAY_IWDG_KEY                                                                                                   \
    "a register of IWDG is written without the key 0x5555 before it (RM " SECTION("21.3.2",                            \
                                                                                  "17.3.2") "): it keeps its value"
#define SAY_IWDG_BUSY                                                                                                  \
    "a register of IWDG is written while IWDG_SR says that it is still taking over the value before (RM " SECTION(     \
        "21.4.2", "17.4.2") ")"
#endif

enum { IWDG_KR = 0x00, IWDG_PR = 0x04, IWDG_RLR = 0x08, IWDG_SR = 0x0c, IWDG_WINR = 0x10 };
enum { KEY_OPEN = 0x5555, KEY_FEED = 0xaaaa, KEY_START = 0xcccc };
enum { PVU = 1, RVU = 2, WVU = 4 };
#ifndef IWDG_HAS_WINDOW
#define IWDG_HAS_WINDOW false
#endif

static uint64_t lsi_fs(const chip *c) {
    return oscillator_ready(c, O_LSI) ? c->rcc.period[O_LSI] : 0;
}

/* fs between two steps of the counter; 0 while LSI is not there */
static uint64_t iwdg_step(const chip *c) {
    uint32_t pr = c->iwdg.now.pr;
    return lsi_fs(c) * (4u << (pr > 6 ? 6 : pr));
}

static uint32_t iwdg_count(const chip *c) {
    const iwdg *w = &c->iwdg;
    uint64_t gone = w->step ? (c->now - w->from) * 1000 / w->step : 0;
    return gone < w->count ? w->count - (uint32_t)gone : 0;
}

/* It goes on from here. RM table 108: with RLR = 0 one step remains. */
static void iwdg_counts(chip *c, uint32_t count) {
    iwdg *w = &c->iwdg;
    w->step = w->on ? iwdg_step(c) : 0;
    w->count = count;
    w->from = c->now;
    wait_time(c, WAIT_IWDG, w->step ? c->now + ((count + 1) * w->step + 999) / 1000 : NEVER);
}

static void iwdg_due(nh_part *p, chip *c, int n) {
    (void)n;
    ask_reset(p, c, RESET_IWDG);
}

static void iwdg_updated(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    iwdg *w = &c->iwdg;
    uint32_t count = iwdg_count(c);
    w->updating = 0;
    w->now = w->next;
    iwdg_counts(c, count);
}

static void iwdg_clock(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    iwdg *w = &c->iwdg;
    if (w->on && iwdg_step(c) != w->step)
        iwdg_counts(c, iwdg_count(c));
    if (w->updating && c->due[WAIT_IWDG_UPDATE] == NEVER && lsi_fs(c))
        wait_time(c, WAIT_IWDG_UPDATE, c->now + 5 * lsi_fs(c) / 1000);
}

static void iwdg_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    c->iwdg = (iwdg){.now = {0, 0xfff, 0xfff}, .next = {0, 0xfff, 0xfff}, .count = 0xfff};
}

static uint32_t iwdg_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    const iwdg *w = &c->iwdg;
    uint32_t value = 0;
    if (IWDG_HAS_WINDOW && (reg & ~3u) == IWDG_WINR) {
        stays(p, c, NEVER);
        return w->now.win >> 8 * (reg & 3) & lanes(bytes);
    }
    switch (reg & ~3u) {
    case IWDG_KR:
        break;
    case IWDG_PR:
        value = w->now.pr;
        break;
    case IWDG_RLR:
        value = w->now.rlr;
        break;
    case IWDG_SR:
        value = w->updating;
        break;
    default:
        no_register(p, SAY_IWDG, reg);
        return 0;
    }
    stays(p, c, NEVER);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void iwdg_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)bytes;
    iwdg *w = &c->iwdg;
    uint32_t what = reg == IWDG_PR ? PVU : reg == IWDG_RLR ? RVU : reg == IWDG_WINR && IWDG_HAS_WINDOW ? WVU : 0;
    if (reg == IWDG_KR) {
        value &= 0xffff;
        w->open = value == KEY_OPEN;
        if (value == KEY_FEED && w->on && iwdg_count(c) > w->now.win) {
            ask_reset(p, c, RESET_IWDG); /* fed before its window: only a chip that has one gets here */
        } else if (value == KEY_FEED) {
            iwdg_counts(c, w->now.rlr);
        } else if (value == KEY_START && !w->on) {
            w->on = c->core.cpu.watched = true;
            oscillator_switch(p, c, O_LSI, true); /* RM 7.2.9: and nobody can switch it off again */
            iwdg_counts(c, w->count);
        }
    } else if (what && !w->open) {
        nh_fault(p, SAY_IWDG_KEY);
    } else if (what & w->updating) {
        nh_fault(p, SAY_IWDG_BUSY);
    } else if (what) {
        if (what == PVU)
            w->next.pr = value & 7;
        else if (what == RVU)
            w->next.rlr = value & 0xfff;
        else
            w->next.win = value & 0xfff;
        w->updating |= (uint8_t)what;
        wait_time(c, WAIT_IWDG_UPDATE, NEVER);
        iwdg_clock(p, c, n);
    } else if (reg != IWDG_SR) {
        no_register(p, SAY_IWDG, reg);
    }
}

static const block_kind iwdg_kind = {.read = iwdg_read, .write = iwdg_write, .reset = iwdg_reset, .clock = iwdg_clock};

/* -------------------------------------------------------- window watchdog */

enum { WWDG_CR = 0x00, WWDG_CFR = 0x04, WWDG_SR = 0x08 };
#define WDGA BIT(7)
#define WWDG_EWI BIT(9)
enum { LAST_COUNT = 0x40 };

static uint64_t wwdg_step(const chip *c) {
    return (uint64_t)bus_cycles(c, B_WWDG) * 4096 << (c->wwdg.cfr >> 7 & 3);
}

static uint32_t wwdg_count(const chip *c) {
    const wwdg *w = &c->wwdg;
    return (uint32_t)(w->count - (c->cycle - w->from) / w->step) & 0x7f;
}

static void wwdg_plan(chip *c) {
    const wwdg *w = &c->wwdg;
    uint32_t steps = w->count - (wwdg_count(c) > LAST_COUNT ? LAST_COUNT : LAST_COUNT - 1);
    wait_cycle(c, WAIT_WWDG, w->on ? w->from + steps * w->step : NEVER);
}

static void wwdg_counts(chip *c, uint32_t count) {
    wwdg *w = &c->wwdg;
    w->step = wwdg_step(c);
    w->count = (uint8_t)count;
    w->from = c->cycle;
    wwdg_plan(c);
}

static void wwdg_tell(nh_part *p, chip *c) {
    wwdg *w = &c->wwdg;
    bool on = w->warned && (w->cfr & WWDG_EWI);
    if (on != w->calls)
        irq_line(p, c, IRQ_WWDG, on);
    w->calls = on;
}

static void wwdg_due(nh_part *p, chip *c, int n) {
    (void)n;
    if (wwdg_count(c) != LAST_COUNT) {
        ask_reset(p, c, RESET_WWDG);
        return;
    }
    c->wwdg.warned = true;
    wwdg_plan(c);
    wwdg_tell(p, c);
}

static void wwdg_clock(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    uint64_t step = c->wwdg.step; /* 0 before wwdg_reset() */
    if (step && step != wwdg_step(c))
        wwdg_counts(c, wwdg_count(c));
}

static void wwdg_reset(nh_part *p, chip *c, int n) {
    (void)n;
    bool called = c->wwdg.calls;
    c->wwdg = (wwdg){.cfr = 0x7f, .calls = called};
    wwdg_counts(c, 0x7f);
    wwdg_tell(p, c);
}

static uint32_t wwdg_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    const wwdg *w = &c->wwdg;
    uint32_t value = 0;
    uint64_t change = NEVER;
    switch (reg & ~3u) {
    case WWDG_CR:
        value = wwdg_count(c) | (w->on ? WDGA : 0);
        change = w->from + ((c->cycle - w->from) / w->step + 1) * w->step;
        break;
    case WWDG_CFR:
        value = w->cfr;
        break;
    case WWDG_SR:
        value = w->warned;
        break;
    default:
        no_register(p, SAY_WWDG, reg);
        return 0;
    }
    stays(p, c, change);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void wwdg_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    wwdg *w = &c->wwdg;
    if (reg == WWDG_CR) {
        /* RM 22.3: too early, or with a counter that has run out */
        if ((w->on && wwdg_count(c) > (w->cfr & 0x7f)) || ((w->on || (value & WDGA)) && !(value & LAST_COUNT)))
            ask_reset(p, c, RESET_WWDG);
        w->on |= !!(value & WDGA);
        c->core.cpu.watched |= w->on;
        wwdg_counts(c, value & 0x7f);
    } else if ((reg & ~3u) == WWDG_CFR) {
        uint32_t count = wwdg_count(c), ewi = w->cfr & WWDG_EWI; /* which only a reset clears */
        w->cfr = (merged(w->cfr, value, reg & 3, bytes) & 0x3ff) | ewi;
        if (w->step != wwdg_step(c))
            wwdg_counts(c, count);
    } else if (reg == WWDG_SR) {
        w->warned &= value & 1;
    } else {
        no_register(p, SAY_WWDG, reg);
    }
    wwdg_tell(p, c);
}

static const block_kind wwdg_kind = {.read = wwdg_read, .write = wwdg_write, .reset = wwdg_reset, .clock = wwdg_clock};
