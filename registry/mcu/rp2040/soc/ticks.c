/* ticks.c - the watchdog of time.c with the register TICK, which only this chip has there (DS 4.7.2). */

enum { DOG_TICK = 0x2c };

static void watch_reset(nh_part *p, chip *c, int n) {
    dog_reset(p, c, n);
    c->tick = TICK_ENABLE;
}

/* TIME in CTRL is to say how much is left. After a start from the RAM it says this on a real chip, whatever is loaded,
 * on or off, while the counter behind it runs and bites in time (examples/truth/records/rp2040-dog-silicon-b2.txt).
 * Nobody has asked yet what it says to a program in the flash; there it counts here as DS 4.7.6 has it. */
#define TIME_FROM_RAM 1000000u

static uint32_t watch_read(nh_part *p, chip *c, int n, uint32_t reg) {
    if (reg == 0 && c->loaded) {
        stays(p, c, NEVER);
        return c->dog.ctrl | TIME_FROM_RAM;
    }
    if (reg != DOG_TICK)
        return dog_read(p, c, n, reg);
    if (!ticker_period(c, 0))
        return c->tick;
    nh_core_steady(p, 0);
    /* COUNT goes down to the next tick. ASSUMPTION: where in a tick it is, for nothing here follows its phase. */
    uint32_t cycles = c->tick & 0x1ff ? c->tick & 0x1ff : 512;
    uint64_t period = c->clk.period[CLK_REF] * cycles;
    uint32_t gone = (uint32_t)(c->now * 1000 % period / c->clk.period[CLK_REF]);
    return c->tick | TICK_RUNNING | (cycles - 1 - gone) << 11;
}

static void watch_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    if (reg != DOG_TICK) {
        dog_write(p, c, n, reg, value, how);
        return;
    }
    c->tick = put(c->tick, value, how) & (TICK_ENABLE | 0x1ff);
    clocks_update(p, c);
}

static const block_kind watch_kind = {
    .read = watch_read, .write = watch_write, .reset = watch_reset, .clock = dog_clock};
