/* rng.c - the generator of random numbers (RM0440 chapter 26). It gives the same ones in each run, for a run has to be
 * the same each time: another row for each device of a chain, but the same for two chips of one device. So it never
 * finds a seed error either. When they come is that of 26.5; between two rounds it is always the length of a whole one.
 */

enum { RNG_CR = 0, RNG_SR = 4, RNG_DR = 8, RNG_WORDS = 4 };
/* RNG_CR */
#define RNGEN BIT(2)
#define RNG_IE BIT(3)
#define CED BIT(5)
/* RNG_SR */
#define DRDY BIT(0)
#define CECS BIT(1)
#define CEIS BIT(5)
/* Cycles of HCLK that the conditioning takes */
#define ROUND 213

/* Periods of the generator's clock in cycles of HCLK */
static uint64_t rng_cycles(const chip *c, uint32_t clocks) {
    return (clocks * kernel_fs(c, B_RNG) + c->rcc.hclk - 1) / c->rcc.hclk;
}

static void rng_tell(nh_part *p, chip *c) {
    rng *r = &c->comms.rng;
    bool on = (r->cr & RNG_IE) && (r->cr & RNGEN) && (r->count || r->late);
    if (on != r->calls)
        irq_line(p, c, IRQ_RNG, on);
    r->calls = on;
}

/* What it has to do next: its start, 26.5, or a round for the four numbers behind those in the buffer. */
static void rng_plan(chip *c) {
    rng *r = &c->comms.rng;
    if (r->works || r->spare || !(r->cr & RNGEN) || !kernel_fs(c, B_RNG))
        return;
    uint64_t cycles = rng_cycles(c, 16);
    if (r->started)
        cycles = cycles > ROUND ? cycles : ROUND;
    else
        cycles = rng_cycles(c, 64) < ROUND ? rng_cycles(c, 128) + 2 * ROUND : rng_cycles(c, 192) + ROUND;
    r->works = true;
    wait_cycle(c, WAIT_RNG, c->cycle + cycles);
}

/* An empty buffer takes the four that wait behind it. */
static void rng_moves(chip *c) {
    rng *r = &c->comms.rng;
    if (!r->count && r->spare) {
        r->count = RNG_WORDS;
        r->spare = false;
    }
    rng_plan(c);
}

static void rng_due(nh_part *p, chip *c, int n) {
    (void)n;
    rng *r = &c->comms.rng;
    wait_cycle(c, WAIT_RNG, NEVER);
    r->works = false;
    r->started = r->spare = true;
    rng_moves(c);
    rng_tell(p, c);
}

/* 26.3.6: the checker wants a clock faster than HCLK / 32. */
static void rng_clock(nh_part *p, chip *c, int n) {
    (void)n;
    rng *r = &c->comms.rng;
    uint64_t period = kernel_fs(c, B_RNG);
    bool slow = (r->cr & RNGEN) && !(r->cr & CED) && (!period || period > 32 * c->rcc.hclk);
    r->late |= slow && !r->slow;
    r->slow = slow;
    if (r->works && !period) {
        r->works = false;
        wait_cycle(c, WAIT_RNG, NEVER);
    }
    rng_plan(c);
    rng_tell(p, c);
}

static void rng_reset(nh_part *p, chip *c, int n) {
    (void)n;
    rng *r = &c->comms.rng;
    *r = (rng){.calls = r->calls, .last = r->last};
    wait_cycle(c, WAIT_RNG, NEVER);
    rng_tell(p, c);
}

/* xorshift32 (G. Marsaglia, 2003), which never gives 0: a chip gives that only after a seed error. */
static uint32_t rng_take(nh_part *p, chip *c) {
    rng *r = &c->comms.rng;
    if (!r->count) {
        nh_fault(p, "RNG_DR is read while DRDY = 0: it gives 0 and no random number (RM 26.3.5)");
        return 0;
    }
    if (!r->last)
        r->last = 0x9e3779b9u * (uint32_t)(nh_node(p) + 1);
    r->last ^= r->last << 13;
    r->last ^= r->last >> 17;
    r->last ^= r->last << 5;
    r->count--;
    rng_moves(c);
    rng_tell(p, c);
    return r->last;
}

static uint32_t rng_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    const rng *r = &c->comms.rng;
    uint32_t value = 0;
    switch (reg & ~3u) {
    case RNG_CR:
        value = r->cr;
        break;
    case RNG_SR:
        value = (r->count ? DRDY : 0) | (r->slow ? CECS : 0) | (r->late ? CEIS : 0);
        break;
    case RNG_DR:
        value = rng_take(p, c);
        return value >> 8 * (reg & 3) & lanes(bytes);
    default:
        no_register(p, "RNG", reg);
        return 0;
    }
    stays(p, c, NEVER);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void rng_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    rng *r = &c->comms.rng;
    switch (reg & ~3u) {
    case RNG_CR:
        value = merged(r->cr, value, reg & 3, bytes) & (RNGEN | RNG_IE | CED);
        if ((r->cr & value & RNGEN) && ((r->cr ^ value) & CED))
            nh_fault(p, "CED in RNG_CR changes while RNGEN = 1 (RM 26.7.1)");
        if (!(r->cr & RNGEN) && (value & RNGEN) && !kernel_fs(c, B_RNG))
            nh_fault(p, "RNG is started without its clock (CLK48SEL in RCC_CCIPR, HSI48ON in RCC_CRRCR)");
        r->cr = value;
        if (!(value & RNGEN) && r->works &&
            !r->started) { /* a chip goes on later where it stood; here it starts anew */
            r->works = false;
            wait_cycle(c, WAIT_RNG, NEVER);
        }
        rng_clock(p, c, n);
        break;
    case RNG_SR:
        r->late &= merged(CEIS, value, reg & 3, bytes) >> 5 & 1;
        rng_tell(p, c);
        break;
    case RNG_DR:
        break;
    default:
        no_register(p, "RNG", reg);
    }
}

static const block_kind rng_kind = {.read = rng_read, .write = rng_write, .reset = rng_reset, .clock = rng_clock};
