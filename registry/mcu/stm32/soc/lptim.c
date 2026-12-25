/* lptim.c - the low-power timer LPTIM1 (RM chapter 33), whose output starts conversions.
 *
 * It counts its own clock from RCC_CCIPR, divided by PRESC. How long a new ARR or CMP takes to its counter is not
 * published: here SYNC_CLOCKS, as many as RM 33.4.6 gives a start. RM 33.4.9 lets the output fall with the match of
 * ARR, but also promises signals of half the clock, for which ARR = 1 has to last a clock: here the output is up while
 * CMP < CNT <= ARR. Flags outlive ENABLE = 0, of which the manual says nothing. Left out: triggers, the encoder, edges
 * of a pin as clock, the set-once and timeout functions, resets of the counter, its pads, and the Stop modes. */

enum {
    LPTIM_ISR = 0x00,
    LPTIM_ICR = 0x04,
    LPTIM_IER = 0x08,
    LPTIM_CFGR = 0x0c,
    LPTIM_CR = 0x10,
    LPTIM_CMP = 0x14,
    LPTIM_ARR = 0x18,
    LPTIM_CNT = 0x1c,
    LPTIM_OR = 0x20
};
/* LPTIM_ISR */
#define CMPM BIT(0)
#define ARRM BIT(1)
#define CMPOK BIT(3)
#define ARROK BIT(4)
#define LPTIM_FLAGS 0x7fu
/* LPTIM_CFGR: CKSEL, TRIGEN, TIMOUT, WAVE, COUNTMODE, ENC */
#define LPTIM_REFUSED (BIT(0) | 3u << 17 | BIT(19) | BIT(20) | BIT(23) | BIT(24))
#define LPTIM_CFGR_BITS 0x21feeedfu
#define WAVPOL BIT(21)
#define PRELOAD BIT(22)
/* LPTIM_CR */
#define LPTIM_ENABLE BIT(0)
#define SNGSTRT BIT(1)
#define CNTSTRT BIT(2)
#define COUNTRST BIT(3)
#define RSTARE BIT(4)
enum { SYNC_CLOCKS = 3, START_CLOCKS = 3, LPTIM_LAST = 0xffff };

static uint64_t lptim_period(const chip *c) {
    return kernel_fs(c, B_LPTIM1) << (c->lptim.cfgr >> 9 & 7);
}

/* `period` in femtoseconds */
static nh_time lptim_after(nh_time from, uint64_t clocks, uint64_t period) {
    return from + (clocks * period + 999) / 1000;
}

static uint32_t lptim_count(const chip *c) {
    const lptim *t = &c->lptim;
    if (!t->runs || !t->period || c->now <= t->from)
        return t->base;
    uint64_t count = t->base + (c->now - t->from) * 1000 / t->period;
    return count > LPTIM_LAST + 1 ? LPTIM_LAST + 1 : (uint32_t)count;
}

static void lptim_tell(nh_part *p, chip *c) {
    lptim *t = &c->lptim;
    bool on = t->isr & t->ier;
    if (on != t->calls)
        irq_line(p, c, IRQ_LPTIM1, on);
    t->calls = on;
}

/* When the counter goes back to 0: one that is past ARR has missed it and runs to its end. */
static uint32_t lptim_wrap(const lptim *t) {
    return t->seen > (int32_t)t->arr_now ? LPTIM_LAST + 1 : t->arr_now + 1;
}

static void lptim_plan(chip *c) {
    const lptim *t = &c->lptim;
    if (!t->runs || !t->period) {
        wait_time(c, WAIT_LPTIM, NEVER);
        return;
    }
    uint32_t next = lptim_wrap(t);
    const uint32_t matches[] = {t->cmp_now, t->cmp_now + 1, t->arr_now};
    for (int i = 0; i < 3; i++)
        if ((int32_t)matches[i] > t->seen && matches[i] < next)
            next = matches[i];
    wait_time(c, WAIT_LPTIM, lptim_after(t->from, next - t->base, t->period));
}

static void lptim_puts(nh_part *p, chip *c, bool high) {
    lptim *t = &c->lptim;
    if (high == t->high)
        return;
    t->high = high;
    adc_hears_lptim(p, c, high != !!(t->cfgr & WAVPOL) ? 1 : 2);
}

static void lptim_loads(lptim *t) {
    t->arr_now = t->arr;
    t->cmp_now = t->cmp;
}

static void lptim_due(nh_part *p, chip *c, int n) {
    (void)n;
    lptim *t = &c->lptim;
    uint32_t count = lptim_count(c), wrap = lptim_wrap(t);
    if (count >= wrap) {
        t->from = lptim_after(t->from, wrap - t->base, t->period);
        t->base = 0;
        t->runs = !t->single;
        t->seen = -1;
        lptim_loads(t);
        lptim_puts(p, c, false);
    } else {
        t->seen = (int32_t)count;
        if (count == t->cmp_now)
            t->isr |= CMPM;
        if (count == t->arr_now)
            t->isr |= ARRM;
        lptim_puts(p, c, count > t->cmp_now);
    }
    lptim_plan(c);
    lptim_tell(p, c);
}

static void lptim_synced(nh_part *p, chip *c, int n) {
    (void)n;
    lptim *t = &c->lptim;
    t->isr |= t->writes;
    t->writes = 0;
    if (!(t->cfgr & PRELOAD) || !t->runs) {
        lptim_loads(t);
        if (t->runs && t->seen >= 0)
            lptim_puts(p, c, t->seen > (int32_t)t->cmp_now);
    }
    lptim_plan(c);
    lptim_tell(p, c);
}

/* The clock that is under way counts anew. */
static void lptim_clock(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    lptim *t = &c->lptim;
    uint64_t period = lptim_period(c);
    if (period == t->period)
        return;
    t->base = lptim_count(c);
    if (t->from < c->now)
        t->from = c->now;
    t->period = period;
    lptim_plan(c);
}

static void lptim_reset(nh_part *p, chip *c, int n) {
    (void)n;
    bool called = c->lptim.calls;
    c->lptim = (lptim){.arr = 1, .arr_now = 1, .seen = -1, .calls = called};
    wait_time(c, WAIT_LPTIM, NEVER);
    wait_time(c, WAIT_LPTIM_SYNC, NEVER);
    lptim_tell(p, c);
}

static uint32_t lptim_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    const lptim *t = &c->lptim;
    if (bytes != 4)
        nh_fault(p, "a register of LPTIM1 is read %d bits wide (RM 33.7: only words)", 8 * bytes);
    uint32_t value = 0;
    switch (reg) {
    case LPTIM_ISR:
        value = t->isr;
        break;
    case LPTIM_ICR:
        break;
    case LPTIM_IER:
        value = t->ier;
        break;
    case LPTIM_CFGR:
        value = t->cfgr;
        break;
    case LPTIM_CR:
        value = t->cr;
        break;
    case LPTIM_CMP:
        value = t->cmp;
        break;
    case LPTIM_ARR:
        value = t->arr;
        break;
    case LPTIM_CNT:
        return lptim_count(c);
    case LPTIM_OR:
        break;
    default:
        no_register(p, "LPTIM1", reg);
        return 0;
    }
    stays(p, c, NEVER);
    return value;
}

/* RM 33.4.6 and 33.4.7 */
static void lptim_starts(nh_part *p, chip *c, bool single) {
    lptim *t = &c->lptim;
    t->single = single;
    if (t->runs)
        return;
    if (t->writes)
        nh_fault(p, "LPTIM1 is started before ARROK and CMPOK say that it has its limits (RM 33.4.10)");
    if (t->arr <= t->cmp)
        nh_fault(p, "ARR of LPTIM1 is %u and CMP %u, but ARR has to be greater (RM 33.4.9)", (unsigned)t->arr,
                 (unsigned)t->cmp);
    if (!t->period)
        nh_fault(p, "LPTIM1 is started, but the clock that LPTIM1SEL in RCC_CCIPR selects for it does not run");
    t->runs = true;
    t->seen = -1;
    t->from = lptim_after(c->now, START_CLOCKS, kernel_fs(c, B_LPTIM1));
    lptim_plan(c);
}

static void write_lptim_cr(nh_part *p, chip *c, uint32_t value) {
    lptim *t = &c->lptim;
    bool on = t->cr & LPTIM_ENABLE;
    if (value & (COUNTRST | RSTARE))
        refuse(p, "a reset of the counter of LPTIM1 (COUNTRST and RSTARE in LPTIM_CR)");
    t->cr = value & LPTIM_ENABLE;
    if (!on && (value & (SNGSTRT | CNTSTRT)))
        nh_fault(p, "LPTIM1 is started while it is off, which it does not hear (RM 33.4.6)");
    else if ((value & (SNGSTRT | CNTSTRT)) == (SNGSTRT | CNTSTRT))
        nh_fault(p, "SNGSTRT and CNTSTRT of LPTIM1 are set at once: the manual does not say which one counts");
    else if (value & (SNGSTRT | CNTSTRT) && t->cr)
        lptim_starts(p, c, value & SNGSTRT);
    if (on && !t->cr) {
        t->runs = false;
        t->base = t->writes = 0;
        lptim_loads(t);
        lptim_puts(p, c, false);
        wait_time(c, WAIT_LPTIM_SYNC, NEVER);
        lptim_plan(c);
    }
}

static void write_lptim_limit(nh_part *p, chip *c, uint32_t *to, uint32_t value, uint32_t flag) {
    lptim *t = &c->lptim;
    const char *name = flag == CMPOK ? "CMP" : "ARR";
    if (!(t->cr & LPTIM_ENABLE)) {
        nh_fault(p, "LPTIM_%s is written while LPTIM1 is off (RM 33.7.6, 33.7.7): it keeps its value", name);
        return;
    }
    if (t->writes & flag)
        nh_fault(p, "LPTIM_%s is written again before %sOK (RM 33.4.10)", name, name);
    *to = value & 0xffff;
    t->writes |= flag;
    wait_time(c, WAIT_LPTIM_SYNC, lptim_after(c->now, SYNC_CLOCKS, kernel_fs(c, B_LPTIM1)));
}

static void lptim_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    lptim *t = &c->lptim;
    if (bytes != 4)
        nh_fault(p, "a register of LPTIM1 is written %d bits wide (RM 33.7: only words)", 8 * bytes);
    switch (reg) {
    case LPTIM_ISR:
    case LPTIM_CNT:
        break; /* read-only */
    case LPTIM_ICR:
        t->isr &= ~(value & LPTIM_FLAGS);
        break;
    case LPTIM_IER:
    case LPTIM_CFGR:
        if (t->cr & LPTIM_ENABLE) {
            nh_fault(p, "%s is written while LPTIM1 is on (RM 33.4.12): it keeps its value",
                     reg == LPTIM_IER ? "LPTIM_IER" : "LPTIM_CFGR");
        } else if (reg == LPTIM_IER) {
            t->ier = value & LPTIM_FLAGS;
        } else {
            if (value & LPTIM_REFUSED)
                refuse(p, "LPTIM1 with a trigger, an encoder, a pin as its clock, TIMOUT or WAVE (LPTIM_CFGR)");
            t->cfgr = value & LPTIM_CFGR_BITS;
            t->period = lptim_period(c);
        }
        break;
    case LPTIM_CR:
        write_lptim_cr(p, c, value);
        break;
    case LPTIM_CMP:
        write_lptim_limit(p, c, &t->cmp, value, CMPOK);
        break;
    case LPTIM_ARR:
        write_lptim_limit(p, c, &t->arr, value, ARROK);
        break;
    case LPTIM_OR:
        if (value)
            refuse(p, "a comparator at an input of LPTIM1 (LPTIM_OR)");
        break;
    default:
        no_register(p, "LPTIM1", reg);
    }
    lptim_tell(p, c);
}

static const block_kind lptim_kind = {
    .read = lptim_read, .write = lptim_write, .reset = lptim_reset, .clock = lptim_clock};
