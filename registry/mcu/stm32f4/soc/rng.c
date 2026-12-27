/* rng.c - the generator of random numbers (RM0090 chapter 24). It gives the same ones in each run, for a run has to be
 * the same each time: another row for each device of a chain, but the same for two chips of one device. So it never
 * finds a seed error either.
 *
 * The next one is ready 40 periods of its clock after the last was read, the longest that 24.4.3 gives. The manual does
 * not say how long the first one takes: the same, which is assumed, and so is that what is ready stays there while
 * RNGEN = 0. */

enum { RNG_CR = 0, RNG_SR = 4, RNG_DR = 8, RNG_PERIODS = 40 };
/* RNG_CR */
#define RNGEN BIT(2)
#define RNG_IE BIT(3)
/* RNG_SR */
#define DRDY BIT(0)
#define CECS BIT(1)
#define CEIS BIT(5)

/* RM 7.3.2: the output of the PLL behind PLLQ */
static uint64_t rng_fs(const chip *c) {
    return oscillator_ready(c, O_PLL) ? c->rcc.period[O_PLL] * (c->rcc.pllcfgr >> 24 & 15) : 0;
}

static void rng_tell(nh_part *p, chip *c) {
    bool on = (c->rng.cr & RNG_IE) && (c->rng.ready || c->rng.late);
    if (on != c->rng.calls)
        irq_line(p, c, IRQ_RNG, on);
    c->rng.calls = on;
}

/* Brings it in line with its clock and with whether it is on. */
static void rng_clock(nh_part *p, chip *c, int n) {
    (void)n;
    uint64_t period = block_on(c, B_RNG) && (c->rng.cr & RNGEN) ? rng_fs(c) : 0;
    /* 24.4.2, CECS. A chip in Stop has neither clock. */
    bool slow = block_on(c, B_RNG) && (c->rng.cr & RNGEN) && (!period || period > 16 * c->rcc.hclk);
    if (period && period != c->rng.period && hertz_of(period) > 48e6 * 1.0025)
        nh_fault(p, "RNG gets %.2f MHz from the PLL behind PLLQ, but works with 48 MHz at the most (RM 7.3.2)",
                 hertz_of(period) / 1e6);
    c->rng.late |= slow && !c->rng.slow;
    c->rng.slow = slow;
    if (c->rng.ready || !period)
        wait_time(c, WAIT_RNG, NEVER);
    else if (period != c->rng.period || c->due[WAIT_RNG] == NEVER)
        wait_time(c, WAIT_RNG, c->now + (RNG_PERIODS * period + 999) / 1000);
    c->rng.period = period;
    rng_tell(p, c);
}

static void rng_due(nh_part *p, chip *c, int n) {
    (void)n;
    wait_time(c, WAIT_RNG, NEVER);
    c->rng.ready = true;
    /* xorshift32 (G. Marsaglia, 2003), which never gives 0 */
    if (!c->random)
        c->random = 0x9e3779b9u * (uint32_t)(nh_node(p) + 1);
    c->random ^= c->random << 13;
    c->random ^= c->random >> 17;
    c->random ^= c->random << 5;
    c->rng.number = c->random;
    rng_tell(p, c);
}

static void rng_reset(nh_part *p, chip *c, int n) {
    (void)n;
    bool calls = c->rng.calls;
    memset(&c->rng, 0, sizeof c->rng);
    c->rng.calls = calls;
    wait_time(c, WAIT_RNG, NEVER);
    rng_tell(p, c);
}

static uint32_t rng_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    if (bytes != 4 || reg > RNG_DR) { /* 24.4: by words */
        no_register(p, "RNG", reg);
        return 0;
    }
    if (reg == RNG_DR) {
        if (!c->rng.ready)
            nh_fault(p, "RNG_DR is read while DRDY = 0: it holds no new random number (RM 24.4.3)");
        c->rng.ready = false;
        rng_clock(p, c, n);
        return c->rng.number;
    }
    stays(p, c, NEVER);
    return reg == RNG_CR ? c->rng.cr : (c->rng.ready ? DRDY : 0) | (c->rng.slow ? CECS : 0) | (c->rng.late ? CEIS : 0);
}

static void rng_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    if (bytes != 4 || reg > RNG_DR) {
        no_register(p, "RNG", reg);
    } else if (reg == RNG_CR) {
        if (!(c->rng.cr & RNGEN) && (value & RNGEN) && !rng_fs(c))
            nh_fault(p, "RNG is started without its clock, that of the PLL behind PLLQ (PLLON in RCC_CR, RM 24.3)");
        c->rng.cr = value & (RNGEN | RNG_IE);
        rng_clock(p, c, n);
    } else if (reg == RNG_SR) {
        c->rng.late &= (value & CEIS) != 0;
        rng_tell(p, c);
    }
}

static const block_kind rng_kind = {.read = rng_read, .write = rng_write, .reset = rng_reset, .clock = rng_clock};
