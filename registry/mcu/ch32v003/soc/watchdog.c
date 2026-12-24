/* watchdog.c - the independent watchdog (IWDG, RM chapter 4) and the window watchdog (WWDG,
 * RM chapter 5). */

/* ------------------------------------------------------------------- IWDG */

enum { IWDG_CTLR = 0x00, IWDG_PSCR = 0x04, IWDG_RLDR = 0x08, IWDG_STATR = 0x0c };
#define PVU BIT(0)
#define RVU BIT(1)
#define IWDG_LATE 5 /* clocks of LSI that a written value takes at most, RM 4.3.4 */

static void iwdg_init(chip *c) {
    c->iwdg.count = c->iwdg.rldr = c->iwdg.rldr_now = 0xfff;
}

static bool iwdg_running(const chip *c) {
    return c->iwdg.running;
}

static nh_time iwdg_tick(const chip *c) {
    return (4u << (c->iwdg.pscr_now < 6 ? c->iwdg.pscr_now : 6)) * c->lsi_tick;
}

/* Without LSI a written value stays where it is. */
static bool iwdg_arrives(chip *c, nh_time *at) {
    if (!*at || !(c->rstsckr & LSIRDY) || c->now < *at)
        return false;
    *at = 0;
    return true;
}

/* Counts on to now and takes over what has crossed to the side of the counter. */
static void iwdg_sync(chip *c) {
    uint64_t ticks = (c->now - c->iwdg.base) / iwdg_tick(c);
    if (!c->iwdg.running || !(c->rstsckr & LSIRDY)) {
        c->iwdg.base = c->now;
    } else if (ticks) {
        c->iwdg.base += ticks * iwdg_tick(c);
        if (ticks > c->iwdg.count)
            ask_reset(c, RESET_IWDG);
        c->iwdg.count -= ticks > c->iwdg.count ? c->iwdg.count : (uint32_t)ticks;
    }
    if (iwdg_arrives(c, &c->iwdg.pscr_at)) {
        c->iwdg.pscr_now = c->iwdg.pscr;
        c->iwdg.base = c->now;
    }
    if (iwdg_arrives(c, &c->iwdg.rldr_at))
        c->iwdg.rldr_now = c->iwdg.rldr;
    /* RM 4.3.4: the program need not wait, so a reload waits for the values. */
    if (c->iwdg.reload && !c->iwdg.pscr_at && !c->iwdg.rldr_at) {
        c->iwdg.reload = false;
        c->iwdg.count = c->iwdg.rldr_now;
        c->iwdg.base = c->now;
    }
}

static void iwdg_plan(chip *c) {
    nh_time when = NEVER;
    if (c->rstsckr & LSIRDY) {
        if (c->iwdg.running)
            when = c->iwdg.base + (c->iwdg.count + 1) * iwdg_tick(c);
        if (c->iwdg.pscr_at && c->iwdg.pscr_at < when)
            when = c->iwdg.pscr_at;
        if (c->iwdg.rldr_at && c->iwdg.rldr_at < when)
            when = c->iwdg.rldr_at;
    }
    wait_for(c, WAIT_IWDG, when);
}

static void iwdg_due(nh_part *p, chip *c) {
    (void)p;
    iwdg_sync(c);
    iwdg_plan(c);
}

/* LSI has started: written values can cross now. */
static void iwdg_clocked(chip *c) {
    if (c->iwdg.pscr_at)
        c->iwdg.pscr_at = c->now + IWDG_LATE * c->lsi_tick;
    if (c->iwdg.rldr_at)
        c->iwdg.rldr_at = c->now + IWDG_LATE * c->lsi_tick;
    c->iwdg.base = c->now;
    iwdg_plan(c);
}

static uint32_t iwdg_read(nh_part *p, chip *c, uint32_t reg) {
    iwdg_sync(c);
    switch (reg) {
    case IWDG_CTLR:
        return 0;
    case IWDG_PSCR:
    case IWDG_RLDR:
        if (reg == IWDG_PSCR ? c->iwdg.pscr_at : c->iwdg.rldr_at)
            nh_fault(p, "IWDG_PSCR or IWDG_RLDR is read before its last value has arrived (RM 4.3.4)");
        return reg == IWDG_PSCR ? c->iwdg.pscr_now : c->iwdg.rldr_now;
    case IWDG_STATR:
        return (c->iwdg.pscr_at ? PVU : 0) | (c->iwdg.rldr_at ? RVU : 0);
    }
    no_register(p, "IWDG", reg);
    return 0;
}

static void iwdg_key(nh_part *p, chip *c, uint32_t key) {
    c->iwdg.unlocked = key == 0x5555;
    if (key == 0xaaaa) {
        c->iwdg.reload = true;
        iwdg_sync(c);
    } else if (key == 0xcccc) {
        c->iwdg.running = c->cpu.watched = true;
        lsi_update(p, c);
    } else if (key != 0x5555) {
        nh_fault(p, "IWDG_CTLR does not know the key 0x%04x", (unsigned)key);
    }
}

static void iwdg_set(nh_part *p, chip *c, uint32_t *to, nh_time *at, uint32_t value) {
    if (!c->iwdg.unlocked) {
        nh_fault(p, "IWDG_PSCR and IWDG_RLDR need the key 0x5555 before they are written (RM 4.2.1)");
    } else if (*at) {
        nh_fault(p, "IWDG_PSCR or IWDG_RLDR is written again before its last value has arrived (RM 4.3.4)");
    } else {
        *to = value;
        *at = c->now + IWDG_LATE * c->lsi_tick;
    }
}

static void iwdg_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    iwdg_sync(c);
    if (reg == IWDG_CTLR)
        iwdg_key(p, c, value & 0xffff);
    else if (reg == IWDG_PSCR)
        iwdg_set(p, c, &c->iwdg.pscr, &c->iwdg.pscr_at, value & 7);
    else if (reg == IWDG_RLDR)
        iwdg_set(p, c, &c->iwdg.rldr, &c->iwdg.rldr_at, value & 0xfff);
    else
        no_register(p, "IWDG", reg);
    iwdg_plan(c);
}

/* ------------------------------------------------------------------- WWDG */

enum { WWDG_CTLR = 0x00, WWDG_CFGR = 0x04, WWDG_STATR = 0x08 };
#define WDGA BIT(7)
#define EWI BIT(9)
#define WWDG_ALIVE 0x40u /* bit 6 of the counter; the chip is reset when it goes */

static void wwdg_init(chip *c) {
    c->wwdg.ctlr = c->wwdg.cfgr = 0x7f;
}

static bool wwdg_clocked(const chip *c) {
    return c->apb1_on & APB1_WWDG;
}

static uint64_t wwdg_tick(const chip *c) {
    return 4096ull << (c->wwdg.cfgr >> 7 & 3);
}

/* Counts on from the last time to now. The counter runs whether the watchdog
 * is active or not. */
static void wwdg_sync(nh_part *p, chip *c) {
    (void)p;
    if (!wwdg_clocked(c)) {
        c->wwdg.base = c->cycle;
        return;
    }
    uint64_t ticks = (c->cycle - c->wwdg.base) / wwdg_tick(c);
    if (!ticks)
        return;
    uint32_t count = c->wwdg.ctlr & 0x7f, to_warning = (count - 0x40) & 0x7f, to_end = (count - 0x3f) & 0x7f;
    c->wwdg.base += ticks * wwdg_tick(c);
    c->wwdg.ctlr = (c->wwdg.ctlr & WDGA) | ((count - (uint32_t)ticks) & 0x7f);
    if (ticks >= (to_warning ? to_warning : 128))
        c->wwdg.statr = 1;
    if ((c->wwdg.ctlr & WDGA) && (ticks >= (to_end ? to_end : 128) || !(count & WWDG_ALIVE)))
        ask_reset(c, RESET_WWDG);
}

static void wwdg_plan(chip *c) {
    uint32_t count = c->wwdg.ctlr & 0x7f;
    uint32_t to_warning = (count - 0x40) & 0x7f, ticks = 0;
    if ((c->wwdg.cfgr & EWI) && !c->wwdg.statr)
        ticks = to_warning ? to_warning : 128;
    if ((c->wwdg.ctlr & WDGA) && (!ticks || count - 0x3f < ticks))
        ticks = count - 0x3f;
    wait_for(c, WAIT_WWDG, ticks && wwdg_clocked(c) ? c->wwdg.base + ticks * wwdg_tick(c) : NEVER);
    irq_line(c, IRQ_WWDG, c->wwdg.statr && (c->wwdg.cfgr & EWI));
}

static void wwdg_due(nh_part *p, chip *c) {
    wwdg_sync(p, c);
    wwdg_plan(c);
}

static void wwdg_reset(chip *c) {
    c->wwdg.statr = 0;
    wwdg_init(c);
    c->wwdg.base = c->cycle;
    wwdg_plan(c);
}

static uint32_t wwdg_read(nh_part *p, chip *c, uint32_t reg) {
    wwdg_sync(p, c);
    switch (reg) {
    case WWDG_CTLR:
        return c->wwdg.ctlr;
    case WWDG_CFGR:
        return c->wwdg.cfgr;
    case WWDG_STATR:
        return c->wwdg.statr;
    }
    no_register(p, "WWDG", reg);
    return 0;
}

static void wwdg_write_ctlr(chip *c, uint32_t value) {
    uint32_t count = c->wwdg.ctlr & 0x7f;
    /* RM 5.2.1: neither before the window opens nor with bit 6 clear. */
    bool early = (c->wwdg.ctlr & WDGA) && count > (c->wwdg.cfgr & 0x7f);
    c->wwdg.ctlr = (c->wwdg.ctlr & WDGA) | (value & 0xff);
    c->cpu.watched |= (value & WDGA) != 0;
    if ((c->wwdg.ctlr & WDGA) && (early || !(value & WWDG_ALIVE)))
        ask_reset(c, RESET_WWDG);
}

static void wwdg_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    wwdg_sync(p, c);
    switch (reg) {
    case WWDG_CTLR:
        wwdg_write_ctlr(c, value);
        break;
    case WWDG_CFGR: /* RM 5.3.2: EWI goes away by a reset only */
        c->wwdg.cfgr = (value & 0x3ff) | (c->wwdg.cfgr & EWI);
        break;
    case WWDG_STATR:
        c->wwdg.statr &= value & 1;
        break;
    default:
        no_register(p, "WWDG", reg);
    }
    wwdg_plan(c);
}
