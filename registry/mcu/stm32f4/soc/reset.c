/* reset.c - why a chip starts anew and what that takes (RM 7.1). The power.c of each chip says how long it lasts, and
 * what its RAM and its supply hold then. */

static void ask_reset(nh_part *p, chip *c, uint32_t cause) {
    (void)p;
    c->reset_wanted |= cause;
    wait_time(c, WAIT_RESET, c->now);
}

static void reset_due(nh_part *p, chip *c, int n) {
    (void)p;
    (void)c;
    (void)n; /* settle() in soc.c does it */
}

/* RAM holds anything at power-on; the same anything each time. */
static uint32_t rubbish(uint32_t n) {
    n = (n + 0x9e3779b9u) * 0x85ebca6bu;
    n = (n ^ n >> 13) * 0xc2b2ae35u;
    return n ^ n >> 16;
}

/* Everything returns to its initial value, the pin NRST goes low for a moment (RM 7.1.2), and the
 * core starts once it is high again. */
static void chip_reset(nh_part *p, chip *c, uint32_t cause) {
    uint32_t bdcr = cause & RESET_POWER ? 0 : c->rcc.bdcr; /* RM 7.1.3: RTC goes on, unless the supply was away. */
    nh_time slow_crystal = c->due[WAIT_LSE];
    nh_core_reset(p);
    memset((char *)c + offsetof(chip, due), 0, sizeof *c - offsetof(chip, due));
    for (int i = 0; i < WAITS; i++)
        c->due[i] = NEVER;
    /* Who asked for an interrupt has just been forgotten in c->shares, so nobody else would take it back. */
    for (int irq = 0; irq < IRQS; irq++)
        irq_line(p, c, irq, false);
    c->replan = true;
    c->reset_wanted = 0;
    c->core.cpu.bitten = (cause & (RESET_IWDG | RESET_WWDG)) != 0;
    c->reset_flags |= cause | RESET_PIN;
    c->held = true;
    c->core.cpu.asleep = 1;
    if (cause != RESET_PIN) {
        nh_drive(p, PIN_NRST, NH_LOW);
        wait_time(c, WAIT_RELEASE, c->now + (cause & RESET_POWER ? POWER_ON_DELAY : RESET_PULSE));
    }
    c->rcc.bdcr = bdcr;
    if (oscillator_wanted(c, O_LSE)) /* also while it starts */
        wait_time(c, WAIT_LSE, slow_crystal);
    if (cause & RESET_POWER) {
        rtc_clear(p, c);
    }
    pwr_reset(c, cause & RESET_POWER);
    rcc_reset(p, c, 0);
    blocks_open(p, c);
    for (int n = 0; n < BLOCKS; n++)
        if (blocks[n].kind->reset && n != B_RCC)
            blocks[n].kind->reset(p, c, blocks[n].n);
    clocks_update(p, c);
}

static void power_up(nh_part *p, chip *c) {
    ram_starts(c);
    pads_find(p, c);
    nh_pull(p, PIN_NRST, NH_HIGH);
    c->nrst = nh_level(p, PIN_NRST);
    chip_reset(p, c, RESET_POWER | RESET_BOR);
}

/* The pulse on NRST is over. If the pin is high at once, no edge comes. */
static void release_due(nh_part *p, chip *c, int n) {
    (void)n;
    nh_drive(p, PIN_NRST, NH_Z);
    if (c->nrst)
        wait_time(c, WAIT_START, c->now + RESET_DELAY);
}

static void nrst_edge(nh_part *p, chip *c, bool high) {
    c->nrst = high;
    if (c->due[WAIT_RELEASE] != NEVER)
        return;
    if (high && c->held)
        wait_time(c, WAIT_START, c->now + RESET_DELAY);
    else if (!high)
        ask_reset(p, c, RESET_PIN);
}

/* The core begins with the vectors to which `from` points. */
static void core_starts(nh_part *p, chip *c, const nh_cortex_chip *from) {
    c->held = false;
    if (c->powered)
        nh_cortex_reset(p, from, c, 0);
    else
        nh_cortex_power(p, from, c, 0);
    c->powered = true;
    pads_refresh(p, c); /* those that were pulled until now */
    supply_current(p, c);
}

/* The end of a reset. RM 2.4: a high level at BOOT0 selects another memory than the flash. */
static void start_due(nh_part *p, chip *c, int n) {
    (void)n;
    if (!nh_firmware_of(p))
        return;
    if (nh_level(p, PIN_BOOT0))
        boots_otherwise(p, c);
    else
        core_starts(p, c, &arm);
}
