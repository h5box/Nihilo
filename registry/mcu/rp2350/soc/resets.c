/* resets.c - who holds what in its reset: RESETS and PSM (DS 7.4 and 7.5), and what waits for a reset. */

/* ------------------------------------------------------------- of the chip */

/* RAM holds anything at power-on; the same anything each time. */
static uint32_t rubbish(uint32_t n) {
    n = (n + 0x9e3779b9u) * 0x85ebca6bu;
    n = (n ^ n >> 13) * 0xc2b2ae35u;
    return n ^ n >> 16;
}

static void ask_reset(chip *c, uint32_t cause) {
    c->cause |= cause;
    wait_time(c, WAIT_RESET, c->now);
}

static void reset_due(nh_part *p, chip *c, int n) {
    (void)p, (void)c, (void)n; /* settle() in frame.c does it */
}

/* -------------------------------------------------------- registers of RESETS */

enum { RESETS_RESET = 0, RESETS_WDSEL = 4, RESETS_DONE = 8 };

static void blocks_hold(nh_part *p, chip *c, uint32_t held) {
    uint32_t changed = c->held_blocks ^ held;
    c->held_blocks = held;
    for (int n = 0; n < BLOCKS; n++) {
        const block *b = &blocks[n];
        if (b->reset == FREE || !(changed >> b->reset & 1))
            continue;
        if ((held >> b->reset & 1) && b->kind->reset)
            b->kind->reset(p, c, b->n);
        if (b->kind->clock)
            b->kind->clock(p, c, b->n);
    }
    if (changed & (BIT(R_PLL_SYS) | BIT(R_PLL_USB)))
        clocks_update(p, c);
}

static uint32_t resets_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    stays(p, c, NEVER);
    switch (reg) {
    case RESETS_RESET:
        return c->held_blocks;
    case RESETS_WDSEL:
        return c->resets_wdsel;
    case RESETS_DONE: /* some cycles later on the chip */
        return ~c->held_blocks & ALL_RESETS;
    }
    return no_register(p, "RESETS", reg);
}

static void resets_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    if (reg == RESETS_RESET)
        blocks_hold(p, c, put(c->held_blocks, value, how) & ALL_RESETS);
    else if (reg == RESETS_WDSEL)
        c->resets_wdsel = put(c->resets_wdsel, value, how) & ALL_RESETS;
    else if (reg != RESETS_DONE)
        no_register(p, "RESETS", reg);
}

static const block_kind resets_kind = {.read = resets_read, .write = resets_write};

/* ----------------------------------------------------------- registers of PSM */

enum { PSM_FRCE_ON = 0, PSM_FRCE_OFF = 4, PSM_WDSEL = 8, PSM_DONE = 12 };

static uint32_t psm_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    stays(p, c, NEVER);
    switch (reg) {
    case PSM_FRCE_ON:
        return c->psm_on;
    case PSM_FRCE_OFF:
        return c->psm_off;
    case PSM_WDSEL:
        return c->psm_wdsel;
    case PSM_DONE:
        return PSM_ALL & ~c->psm_off;
    }
    return no_register(p, "PSM", reg);
}

static void psm_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    if (reg == PSM_FRCE_ON) {
        c->psm_on = put(c->psm_on, value, how) & PSM_ALL;
    } else if (reg == PSM_FRCE_OFF) {
        c->psm_off = put(c->psm_off, value, how) & PSM_ALL;
        if (c->psm_off & ~PSM_PROC1)
            refuse(p, "holding more than core 1 in reset (PSM_FRCE_OFF)");
    } else if (reg == PSM_WDSEL) {
        c->psm_wdsel = put(c->psm_wdsel, value, how) & PSM_ALL;
    } else if (reg != PSM_DONE) {
        no_register(p, "PSM", reg);
    }
}

static const block_kind psm_kind = {.read = psm_read, .write = psm_write};
