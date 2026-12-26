/* ticks.c - the generators of ticks (DS 8.5). */

/* DS 8.5: every so many cycles of clk_ref, 0 for 512 of them, is an assumption */
static uint64_t ticker_period(const chip *c, int ticker) {
    uint32_t cycles = c->ticks.cycles[ticker];
    return c->ticks.on >> ticker & 1 ? c->clk.period[CLK_REF] * (cycles ? cycles : 512) : 0;
}

static void ticks_reset(nh_part *p, chip *c, int n) {
    (void)p, (void)n;
    memset(&c->ticks, 0, sizeof c->ticks);
}

static uint32_t ticks_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    uint32_t which = reg / 12;
    stays(p, c, NEVER);
    if (which >= TICKERS)
        return no_register(p, "TICKS", reg);
    if (reg % 12 == 0)
        return c->ticks.on >> which & 1 ? 3 : 0;
    if (reg % 12 == 4)
        return c->ticks.cycles[which];
    nh_core_steady(p, 0);
    refuse(p, "the counters of the tick generators (TICKS_.._COUNT)");
    return 0;
}

static void ticks_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    uint32_t which = reg / 12;
    if (which >= TICKERS) {
        no_register(p, "TICKS", reg);
        return;
    }
    if (reg % 12 == 4)
        c->ticks.cycles[which] = put(c->ticks.cycles[which], value, how) & 0x1ff;
    else if (reg % 12 == 0)
        c->ticks.on = (c->ticks.on & ~BIT(which)) | (put(c->ticks.on >> which & 1, value, how) & 1) << which;
    clocks_update(p, c);
}

static const block_kind ticks_kind = {.read = ticks_read, .write = ticks_write, .reset = ticks_reset};
