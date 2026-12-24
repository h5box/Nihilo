/* crs.c - the clock recovery system (RM chapter 8), which trims HSI48 by the frames of USB.
 *
 * The manual does not say where the counter stands when it is switched on: here the first SYNC only
 * starts it. Left out: a pin or LSE as the source of SYNC, and what the supply does to HSI48. */

enum { CRS_CR = 0x00, CRS_CFGR = 0x04, CRS_ISR = 0x08, CRS_ICR = 0x0c };
#define CRS_CEN BIT(5)
#define CRS_AUTOTRIM BIT(6)
#define CRS_SWSYNC BIT(7)
#define CRS_TRIM (127u << 8)
/* CRS_ISR; the lower four have their enables and clears at the same places */
#define SYNCOK BIT(0)
#define SYNCWARN BIT(1)
#define CRS_ERR BIT(2)
#define ESYNC BIT(3)
#define SYNCERR BIT(8)
#define SYNCMISS BIT(9)
#define TRIMOVF BIT(10)
#define FEDIR BIT(15)
enum { SYNC_OF_USB = 2, TRIM_MIDDLE = 64 };

/* DS table 43: 0.11 % for a step, typical */
static double crs_trim(const chip *c) {
    return ((int)(c->comms.crs.cr >> 8 & 127) - TRIM_MIDDLE) * 0.0011;
}

static void crs_tell(nh_part *p, chip *c) {
    crs *s = &c->comms.crs;
    s->isr = s->isr & (SYNCERR | SYNCMISS | TRIMOVF) ? s->isr | CRS_ERR : s->isr & ~CRS_ERR;
    bool on = s->isr & s->cr & 15;
    if (on != s->calls)
        irq_line(p, c, IRQ_CRS, on);
    s->calls = on;
}

static uint32_t crs_limit(const crs *s) {
    return 128 * (s->cfgr >> 16 & 255);
}

/* Periods of HSI48 since the last SYNC */
static uint64_t crs_counted(const chip *c) {
    uint64_t period = c->rcc.period[O_HSI48];
    return period ? (c->now - c->comms.crs.from) * 1000 / period : 0;
}

static void crs_plan(chip *c) {
    const crs *s = &c->comms.crs;
    uint64_t count = s->next == CRS_EXPECTS ? s->cfgr & 0xffff : (uint64_t)(s->cfgr & 0xffff) + crs_limit(s);
    wait_time(c, WAIT_CRS, s->next == CRS_WAITS ? NEVER : s->from + (count * c->rcc.period[O_HSI48] + 999) / 1000);
}

static void crs_due(nh_part *p, chip *c, int n) {
    (void)n;
    crs *s = &c->comms.crs;
    s->isr |= s->next == CRS_EXPECTS ? ESYNC : SYNCMISS;
    s->next = s->next == CRS_EXPECTS ? CRS_MISSES : CRS_WAITS;
    s->started = s->next != CRS_WAITS;
    crs_plan(c);
    crs_tell(p, c);
}

/* RM 8.4.5 */
static void crs_judge(nh_part *p, chip *c) {
    crs *s = &c->comms.crs;
    uint64_t reload = s->cfgr & 0xffff, counted = crs_counted(c);
    bool slow = counted < reload;
    uint32_t error = (uint32_t)(slow ? reload - counted : counted - reload), limit = s->cfgr >> 16 & 255;
    s->isr = (s->isr & 0x7fff) | error << 16 | (slow ? FEDIR : 0);
    int steps = error < limit ? 0 : error < 3 * limit ? 1 : 2;
    if (error >= crs_limit(s)) {
        s->isr |= SYNCERR;
        return;
    }
    s->isr |= steps < 2 ? SYNCOK : SYNCWARN;
    if (!steps || !(s->cr & CRS_AUTOTRIM))
        return;
    int trim = (int)(s->cr >> 8 & 127) + (slow ? steps : -steps);
    if (trim < 0 || trim > 127) {
        s->isr |= TRIMOVF;
        trim = trim < 0 ? 0 : 127;
    }
    s->cr = (s->cr & ~CRS_TRIM) | (uint32_t)trim << 8;
    clocks_update(p, c);
}

static void crs_sync(nh_part *p, chip *c, uint32_t source) {
    crs *s = &c->comms.crs;
    if (!(s->cr & CRS_CEN) || !c->rcc.period[O_HSI48] || source != (s->cfgr >> 28 & 3))
        return;
    if (++s->divided < 1u << (s->cfgr >> 24 & 7))
        return;
    s->divided = 0;
    if (s->started)
        crs_judge(p, c);
    s->started = true;
    s->next = CRS_EXPECTS;
    s->from = c->now;
    crs_plan(c);
    crs_tell(p, c);
}

static void crs_reset(nh_part *p, chip *c, int n) {
    (void)n;
    bool called = c->comms.crs.calls;
    c->comms.crs = (crs){.cr = TRIM_MIDDLE << 8, .cfgr = 0x2022bb7f, .calls = called};
    wait_time(c, WAIT_CRS, NEVER);
    crs_tell(p, c);
}

static uint32_t crs_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    const crs *s = &c->comms.crs;
    uint32_t value = 0;
    switch (reg & ~3u) {
    case CRS_CR:
        value = s->cr;
        break;
    case CRS_CFGR:
        value = s->cfgr;
        break;
    case CRS_ISR:
        value = s->isr;
        break;
    case CRS_ICR:
        break;
    default:
        no_register(p, "CRS", reg);
        return 0;
    }
    stays(p, c, NEVER);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void crs_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    crs *s = &c->comms.crs;
    if (bytes != 4)
        nh_fault(p, "a register of CRS is written %d bits wide (RM 8.7: only words)", 8 * bytes);
    if (reg == CRS_CR) {
        uint32_t old = s->cr, kept = old & value & CRS_AUTOTRIM ? CRS_TRIM : 0;
        s->cr = (value & (0x7f6f & ~kept)) | (old & kept);
        if (s->cr & CRS_CEN && (s->cfgr >> 28 & 3) != SYNC_OF_USB)
            refuse(p, "SYNC from a pin or from LSE (SYNCSRC in CRS_CFGR)");
        if (!(s->cr & CRS_CEN)) {
            s->started = false;
            s->divided = 0;
            s->next = CRS_WAITS;
            crs_plan(c);
        }
        if ((old ^ s->cr) & CRS_TRIM)
            clocks_update(p, c);
        if (value & CRS_SWSYNC)
            crs_sync(p, c, s->cfgr >> 28 & 3);
    } else if (reg == CRS_CFGR) {
        if (s->cr & CRS_CEN)
            nh_fault(p, "CRS_CFGR is written while CEN = 1 (RM 8.7.2): it keeps its value");
        else
            s->cfgr = value & 0xb7ffffff;
    } else if (reg == CRS_ICR) {
        s->isr &= ~(value & 11) & ~(value & CRS_ERR ? SYNCERR | SYNCMISS | TRIMOVF : 0);
    } else if (reg != CRS_ISR) {
        no_register(p, "CRS", reg);
    }
    crs_tell(p, c);
}

static const block_kind crs_kind = {.read = crs_read, .write = crs_write, .reset = crs_reset};
