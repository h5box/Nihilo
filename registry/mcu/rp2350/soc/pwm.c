/* pwm.c - the slices of PWM (DS 12.5). All of them count clk_sys; the time between two steps of the counter is
 * kept in sixteenths of a cycle, so that a fractional divider places each step as its delta-sigma
 * modulator does, to a cycle. */

enum { PWM_CSR = 0x00, PWM_DIV = 0x04, PWM_CTR = 0x08, PWM_CC = 0x0c, PWM_TOP = 0x10, PWM_STRIDE = 0x14 };
enum {
    PWM_EN = SLICES * PWM_STRIDE,
    PWM_INTR = PWM_EN + 4,
    PWM_INTE0 = PWM_EN + 8, /* then INTF and INTS, and the same for each further line */
    PWM_END = PWM_INTE0 + 12 * PWM_LINES,
};
#define CSR_EN BIT(0)
#define CSR_PH_CORRECT BIT(1)
#define CSR_A_INV BIT(2)
#define CSR_B_INV BIT(3)
#define CSR_PH_RET BIT(6)
#define CSR_PH_ADV BIT(7)
enum { DIVMODE_FREE, DIVMODE_LEVEL, DIVMODE_RISE, DIVMODE_FALL };

static uint32_t slice_mode(const slice *s) {
    return s->csr >> 4 & 3;
}

/* A step of the counter, in sixteenths of a cycle; 0 for INT is 256. */
static uint64_t slice_step(const slice *s) {
    return s->div >> 4 ? s->div : 4096;
}

/* Steps in a period: up, and with PH_CORRECT down again. At both ends it stands for two of them. */
static uint64_t slice_steps(const slice *s) {
    return (uint64_t)(s->top_now + 1) << !!(s->csr & CSR_PH_CORRECT);
}

static uint32_t slice_counter(const slice *s) {
    uint64_t step = s->gone / slice_step(s);
    return (uint32_t)(step <= s->top_now ? step : 2 * (uint64_t)s->top_now + 1 - step);
}

/* Whether it counts by itself, not from edge to edge at its input B */
static bool slice_free(const slice *s) {
    return (s->csr & CSR_EN) && (slice_mode(s) == DIVMODE_FREE || (slice_mode(s) == DIVMODE_LEVEL && s->b));
}

/* Goes on by so much, and says whether it has got to the end of a period. */
static bool slice_goes(slice *s, uint64_t sixteenths) {
    s->gone += sixteenths;
    uint64_t length = slice_steps(s) * slice_step(s);
    if (s->gone < length)
        return false;
    s->gone -= length;
    s->cc_now = s->cc; /* DS 12.5.2.6 */
    s->top_now = s->top;
    s->gone %= slice_steps(s) * slice_step(s);
    return true;
}

/* Its first step comes with the first cycle: so a real RP2040 does it (examples/truth/records, pwm_first_wrap_). */
static void slice_starts(slice *s) {
    s->gone = s->gone / slice_step(s) * slice_step(s) + slice_step(s) - 16;
}

static void pwm_irq(nh_part *p, chip *c) {
    for (int i = 0; i < PWM_LINES; i++)
        irq_line(p, c, IRQ_PWM_WRAP_0 + i, (c->pwm.raw & c->pwm.inte[i]) | c->pwm.intf[i]);
}

static void slice_wraps(nh_part *p, chip *c, int n) {
    c->pwm.raw |= BIT(n);
    dma_pulse(c, DREQ_PWM_WRAP0 + (uint32_t)n);
    pwm_irq(p, c);
}

/* Brings a slice up to now. */
static void slice_look(nh_part *p, chip *c, int n) {
    slice *s = &c->pwm.slice[n];
    uint64_t cycles = c->cycle - s->at;
    s->at = c->cycle;
    if (slice_free(s) && slice_goes(s, 16 * cycles))
        slice_wraps(p, c, n);
}

static wire pwm_out(const chip *c, int signal) {
    const slice *s = &c->pwm.slice[signal / 2];
    bool b = signal % 2;
    uint32_t level = b ? s->cc_now >> 16 : s->cc_now & 0xffff;
    /* DS 12.5.2.4: B is an input in the other modes. */
    return (wire){(slice_counter(s) < level) != !!(s->csr & (b ? CSR_B_INV : CSR_A_INV)),
                  !b || slice_mode(s) == DIVMODE_FREE};
}

/* Whose interrupts somebody wants */
static uint32_t slices_minded(const chip *c) {
    uint32_t all = 0;
    for (int i = 0; i < PWM_LINES; i++)
        all |= c->pwm.inte[i];
    return all;
}

static bool slice_asked(const chip *c, int n) {
    return c->io.with[SIG_PWM + 2 * n] | c->io.with[SIG_PWM + 2 * n + 1] | (slices_minded(c) >> n & 1) |
           dma_waits_for(c, DREQ_PWM_WRAP0 + (uint32_t)n);
}

/* The next cycle in which an output changes or the period ends, if anybody wants to know. */
static void slice_plan(chip *c, int n) {
    const slice *s = &c->pwm.slice[n];
    if (!slice_free(s) || !slice_asked(c, n)) {
        wait_cycle(c, WAIT_PWM0 + n, NEVER);
        return;
    }
    uint64_t steps = slice_steps(s), next = steps, now = s->gone / slice_step(s);
    for (int b = 0; b < 2; b++) {
        uint64_t level = b ? s->cc_now >> 16 : s->cc_now & 0xffff;
        if (!c->io.with[SIG_PWM + 2 * n + b] || level > s->top_now)
            continue;
        if (level > now)
            next = level < next ? level : next;
        else if ((s->csr & CSR_PH_CORRECT) && steps - level > now)
            next = steps - level < next ? steps - level : next;
    }
    uint64_t left = next * slice_step(s) - s->gone;
    wait_cycle(c, WAIT_PWM0 + n, s->at + (left + 15) / 16);
}

/* Somebody begins to wait for the end of its period. */
static void slice_looks(nh_part *p, chip *c, int n) {
    slice_look(p, c, n);
    slice_plan(c, n);
}

static void slice_tell(nh_part *p, chip *c, int n) {
    signal_out(p, c, SIG_PWM + 2 * n);
    signal_out(p, c, SIG_PWM + 2 * n + 1);
    slice_plan(c, n);
}

static void pwm_due(nh_part *p, chip *c, int n) {
    slice_look(p, c, n);
    slice_tell(p, c, n);
}

/* Its input B, or which pads have its signals. */
static void pwm_in(nh_part *p, chip *c, int n) {
    slice *s = &c->pwm.slice[n];
    slice_look(p, c, n);
    bool b = signal_in(c, SIG_PWM + 2 * n + 1), rises = b && !s->b, falls = !b && s->b;
    uint32_t mode = slice_mode(s);
    s->b = b;
    if ((s->csr & CSR_EN) && ((mode == DIVMODE_RISE && rises) || (mode == DIVMODE_FALL && falls)) && slice_goes(s, 16))
        slice_wraps(p, c, n);
    slice_tell(p, c, n);
}

static void pwm_reset(nh_part *p, chip *c, int n) {
    (void)n;
    memset(&c->pwm, 0, sizeof c->pwm);
    for (int i = 0; i < SLICES; i++) {
        slice *s = &c->pwm.slice[i];
        s->div = 16;
        s->top = s->top_now = 0xffff;
        s->at = c->cycle;
        if (i < PADDED_SLICES)
            s->b = signal_in(c, SIG_PWM + 2 * i + 1);
        if (i < PADDED_SLICES)
            slice_tell(p, c, i);
    }
    pwm_irq(p, c);
}

static uint32_t pwm_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    if (reg < PWM_EN) {
        uint32_t i = reg / PWM_STRIDE, what = reg % PWM_STRIDE;
        slice *s = &c->pwm.slice[i];
        if (what == PWM_CTR) {
            slice_look(p, c, (int)i);
            slice_plan(c, (int)i);
            return slice_counter(s);
        }
        stays(p, c, NEVER);
        return what == PWM_CSR ? s->csr : what == PWM_DIV ? s->div : what == PWM_CC ? s->cc : s->top;
    }
    if (reg == PWM_EN) {
        uint32_t on = 0;
        for (int i = 0; i < SLICES; i++)
            on |= (c->pwm.slice[i].csr & CSR_EN) << i;
        return on;
    }
    for (int i = 0; i < SLICES; i++) /* of those whose end of a period nobody waits for */
        slice_look(p, c, i), slice_plan(c, i);
    if (reg == PWM_INTR)
        return c->pwm.raw;
    if (reg >= PWM_END)
        return no_register(p, "PWM", reg);
    uint32_t line = (reg - PWM_INTE0) / 12, what = (reg - PWM_INTE0) / 4 % 3;
    return what == 0   ? c->pwm.inte[line]
           : what == 1 ? c->pwm.intf[line]
                       : (c->pwm.raw & c->pwm.inte[line]) | c->pwm.intf[line];
}

/* The part of a step that has gone by does not outlive another divider. */
static void slice_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    slice *s = &c->pwm.slice[n];
    uint64_t steps = s->gone / slice_step(s);
    slice_look(p, c, n);
    switch (reg) {
    case PWM_CSR: {
        uint32_t next = put(s->csr & 0x3f, value, how) & 0xff;
        steps = s->gone / slice_step(s);
        uint64_t part = s->gone % slice_step(s);
        if (how == CLEAR)
            next &= 0x3f;
        if (next & CSR_PH_ADV && slice_step(s) < 32)
            nh_fault(p, "PH_ADV is set in CH%d_CSR while the slice counts with each cycle, or almost (DS 12.5.3)", n);
        if (next & ~s->csr & CSR_EN)
            part = slice_step(s) - 16;
        s->csr = next & 0x3f;
        s->gone = steps % slice_steps(s) * slice_step(s) + part;
        if (next & CSR_PH_ADV)
            slice_goes(s, slice_step(s));
        if ((next & CSR_PH_RET) && s->gone >= slice_step(s))
            s->gone -= slice_step(s);
        break;
    }
    case PWM_DIV:
        steps = s->gone / slice_step(s);
        s->div = put(s->div, value, how) & 0xfff;
        if (!(s->div >> 4) && (s->div & 15))
            nh_fault(p, "CH%d_DIV has a fraction with INT = 0, which stands for 256 (DS 12.5.2.6)", n);
        s->gone = steps * slice_step(s);
        break;
    case PWM_CTR:
        value = put(slice_counter(s), value, how) & 0xffff;
        s->top_now = value > s->top_now ? 0xffff : s->top_now; /* it counts on to there */
        s->gone = value * slice_step(s);
        break;
    case PWM_CC:
        s->cc = put(s->cc, value, how);
        break;
    default:
        s->top = put(s->top, value, how) & 0xffff;
    }
    /* Measured on an RP2040 (examples/truth/records/rp2040-silicon-b2.txt): only a slice that runs keeps them until its
     * period ends. */
    if ((reg == PWM_CC || reg == PWM_TOP) && !(s->csr & CSR_EN)) {
        s->cc_now = s->cc;
        s->top_now = slice_counter(s) > s->top ? 0xffff : s->top;
    }
    slice_tell(p, c, n);
}

static void pwm_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    if (reg < PWM_EN) {
        int i = (int)(reg / PWM_STRIDE);
        slice_write(p, c, i, reg % PWM_STRIDE, value, how);
        return;
    }
    uint32_t was = pwm_read(p, c, n, reg);
    if (reg == PWM_EN) {
        value = put(was, value, how);
        for (int i = 0; i < SLICES; i++) {
            slice *s = &c->pwm.slice[i];
            slice_look(p, c, i);
            if ((value >> i & 1) & ~s->csr)
                slice_starts(s);
            s->csr = (s->csr & ~CSR_EN) | (value >> i & 1);
        }
    } else if (reg == PWM_INTR) {
        c->pwm.raw &= ~value;
    } else if (reg < PWM_END) {
        uint32_t line = (reg - PWM_INTE0) / 12, what = (reg - PWM_INTE0) / 4 % 3;
        if (what < 2)
            (what ? c->pwm.intf : c->pwm.inte)[line] = put(was, value, how) & (BIT(SLICES) - 1);
    }
    for (int i = 0; i < PADDED_SLICES; i++)
        slice_tell(p, c, i);
    for (int i = PADDED_SLICES; i < SLICES; i++)
        slice_plan(c, i);
    pwm_irq(p, c);
}

static const block_kind pwm_kind = {.read = pwm_read, .write = pwm_write, .reset = pwm_reset};
