/* calls.c - a function of the ROM that is called: rom.c has the table of what there is, functions[], and
 * rom_lookup(), with which a program finds them. */

/* While a function is at work the core stays at its beginning, where interrupts find it and return to. */
static void rom_keeps(nh_part *p, chip *c) {
    c->rom.inside = true;
    c->core.cpu.asleep = 1;
    flash_watched(p, c);
}
static void rom_returns(nh_part *p, chip *c, uint32_t cycles) {
    memset(&c->rom, 0, sizeof c->rom);
    wait_cycle(c, WAIT_ROM, NEVER);
    nh_cortex_returns(p, c, cycles);
}
static void rom_done(nh_part *p, chip *c) {
    if (c->rom.inside)
        rom_returns(p, c, 1);
}
static void rom_due(nh_part *p, chip *c, int n) {
    (void)n;
    rom_done(p, c);
}
/* After nh_cortex_look(), which may have begun an interrupt */
static void rom_left(nh_part *p, chip *c) {
    if (!c->rom.inside || c->core.cpu.asleep)
        return;
    c->rom.inside = false;
    if (c->due[WAIT_ROM] != NEVER) {
        c->rom.left = c->due[WAIT_ROM] - c->cycle + 1;
        wait_cycle(c, WAIT_ROM, NEVER);
    }
    flash_watches(p, c);
}

/* The core wants to execute at an address of the ROM. False if no function begins there. */
static bool rom_called(nh_part *p, chip *c, uint32_t at) {
    uint32_t *r = c->core.cpu.x, n = (at - ROM_FUNCTIONS) / 4;
    if (at == ROM_LOOKUP) {
        r[0] = rom_lookup(p, r[0], r[1]);
        nh_cortex_returns(p, c, LOOKUP_CYCLES);
        return true;
    }
    if (at < ROM_FUNCTIONS || at % 4 || n >= FUNCTIONS)
        return false;
    if (c->rom.at == at && c->rom.back == r[14]) { /* an interrupt is over */
        if (!c->flash.now && !c->rom.left) {
            rom_returns(p, c, CALL_CYCLES);
            return true;
        }
        rom_keeps(p, c);
        if (c->rom.left)
            wait_cycle(c, WAIT_ROM, c->cycle + c->rom.left);
        c->rom.left = 0;
        return true;
    }
    uint32_t cycles = CALL_CYCLES;
    if (functions[n].does) {
        cycles = functions[n].does(p, c);
    } else {
        nh_fault(p, "%s() of the ROM is not modelled", functions[n].name);
        r[0] = ~0u; /* most of them say with a negative number that they failed */
    }
    if (cycles == LATER || cycles > AT_ONCE) {
        c->rom.at = at, c->rom.back = r[14];
        rom_keeps(p, c);
        if (cycles != LATER)
            wait_cycle(c, WAIT_ROM, c->cycle + cycles);
    } else {
        nh_cortex_returns(p, c, cycles);
    }
    return true;
}
