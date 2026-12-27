/* comp.c - the comparators (RM chapter 24). Errors at the inputs (DS table 73: -9 to 3 mV) and of the scaler (10 mV)
 * are left out. */

/* DS table 73: typical delay, in ps; time to start, which has only a maximum; that of the scaler, typical */
#define COMP_DELAY ((nh_time)16700)
#define COMP_STARTS (5 * NH_US)
#define COMP_SCALER_STARTS (100 * NH_US)

#define COMP_EN BIT(0)
#define COMP_INMSEL(csr) ((csr) >> 4 & 7)
#define COMP_INPSEL BIT(8)
#define COMP_POL BIT(15)
#define COMP_HYST(csr) ((csr) >> 16 & 7)
#define COMP_BLANKSEL(csr) ((csr) >> 19 & 7)
#define COMP_BRGEN BIT(22)
#define COMP_SCALEN BIT(23)
#define COMP_VALUE BIT(30)
#define COMP_LOCK BIT(31)
#define COMP_BITS 0x80ff8171u

/* RM tables 199 and 200, INMSEL from 4 on, and the lines of EXTI, table 101 */
typedef struct comp_traits {
    uint8_t block, line, plus[2], dac3, dac1, minus[2]; /* number of the converter * 2 + channel */
} comp_traits;
enum { FROM_DAC1 = 0, FROM_DAC3 = 2, FROM_DAC2 = 4, FROM_DAC4 = 6 };
static const comp_traits comp_has[COMPARATORS] = {
    {B_COMP1, 21, {PA1, PB1}, FROM_DAC3, FROM_DAC1, {PA4, PA0}},
    {B_COMP2, 22, {PA7, PA3}, FROM_DAC3 + 1, FROM_DAC1 + 1, {PA5, PA2}},
    {B_COMP3, 29, {PA0, PC1}, FROM_DAC3, FROM_DAC1, {PF1, PC0}},
    {B_COMP4, 30, {PB0, PE7}, FROM_DAC3 + 1, FROM_DAC1, {PE8, PB2}},
#ifdef CHIP_IS_BIG
    {B_COMP5, 31, {PB13, PD12}, FROM_DAC4, FROM_DAC1 + 1, {PB10, PD13}},
    {B_COMP6, 32, {PB11, PD11}, FROM_DAC4 + 1, FROM_DAC2, {PD10, PB15}},
    {B_COMP7, 33, {PB14, PD14}, FROM_DAC4, FROM_DAC2, {PD15, PB12}},
#endif
};

/* RM table 201: timer and channel that blank a comparator, by BLANKSEL - 1 */
#define BLANK(timer, channel) (B_##timer << 3 | ((channel) - 1))
#ifndef CHIP_IS_BIG
#define B_TIM20 0 /* not there: the refusal comes first */
#endif
static const uint16_t comp_blanking[7][7] = {
    {BLANK(TIM1, 5), BLANK(TIM1, 5), BLANK(TIM1, 5), BLANK(TIM3, 4), BLANK(TIM2, 3), BLANK(TIM8, 5), BLANK(TIM1, 5)},
    {BLANK(TIM2, 3), BLANK(TIM2, 3), BLANK(TIM3, 3), BLANK(TIM8, 5), BLANK(TIM8, 5), BLANK(TIM2, 4), BLANK(TIM8, 5)},
    {BLANK(TIM3, 3), BLANK(TIM3, 3), BLANK(TIM2, 4), BLANK(TIM15, 1), BLANK(TIM3, 3), BLANK(TIM15, 2), BLANK(TIM3, 3)},
    {BLANK(TIM8, 5), BLANK(TIM8, 5), BLANK(TIM8, 5), BLANK(TIM1, 5), BLANK(TIM1, 5), BLANK(TIM1, 5), BLANK(TIM15, 2)},
    {BLANK(TIM20, 5), BLANK(TIM20, 5), BLANK(TIM20, 5), BLANK(TIM20, 5), BLANK(TIM20, 5), BLANK(TIM20, 5),
     BLANK(TIM20, 5)},
    {BLANK(TIM15, 1), BLANK(TIM15, 1), BLANK(TIM15, 1), BLANK(TIM15, 1), BLANK(TIM15, 1), BLANK(TIM15, 1),
     BLANK(TIM15, 1)},
    {BLANK(TIM4, 3), BLANK(TIM4, 3), BLANK(TIM4, 3), BLANK(TIM4, 3), BLANK(TIM4, 3), BLANK(TIM4, 3), BLANK(TIM4, 3)},
};

/* The references of timer n that blank some comparator */
static uint32_t comp_blanks(const chip *c, int n) {
    uint32_t channels = 0;
    for (int i = 0; i < COMPARATORS; i++) {
        uint32_t csr = c->comp[i].csr, select = COMP_BLANKSEL(csr);
        uint32_t by = select ? comp_blanking[select - 1][i] : 0;
        if (csr & COMP_EN && select && by >> 3 == traits[n].block)
            channels |= BIT(by & 7);
    }
    return channels;
}

static bool comp_blanked(const chip *c, int i) {
    for (int n = 0; n < TIMERS; n++) {
        uint32_t select = COMP_BLANKSEL(c->comp[i].csr), by = select ? comp_blanking[select - 1][i] : 0;
        if (select && by >> 3 == traits[n].block)
            return c->tim[n].clocked && c->tim[n].refc >> (by & 7) & 1;
    }
    return false;
}

/* What goes to pins, timers and EXTI: figure 168 */
static bool comp_out(const chip *c, int i) {
    return (c->comp[i].high && !comp_blanked(c, i)) != ((c->comp[i].csr & COMP_POL) != 0);
}

static nh_time comp_delay(const chip *c, int i) {
    (void)c, (void)i;
    return COMP_DELAY;
}

#define COMP_NAME "COMP"
#define COMP_CITE "RM 24.3.2"
#include "comp_look.c"

static double comp_threshold(nh_part *p, chip *c, int i) {
    const comp_traits *has = &comp_has[i];
    uint32_t select = COMP_INMSEL(c->comp[i].csr), scaler = 0;
    if (select >= 6)
        return comp_pad(p, c, i, has->minus[select - 6]);
    if (select >= 4) {
        int from = select == 4 ? has->dac3 : has->dac1;
        return dac_volts(p, c, from >> 1, from & 1);
    }
    for (int k = 0; k < COMPARATORS; k++)
        scaler |= c->comp[k].csr;
    if (!(scaler & COMP_SCALEN))
        nh_fault(p, "COMP%d compares with VREFINT, but no SCALEN is set (RM 24.6.1)", i + 1);
    double whole = nh_stimulus(p, STIM_REFERENCE);
    return scaler & COMP_BRGEN ? whole * (select + 1) / 4 : whole;
}

/* How far the plus input is above the point where the output changes. */
static double comp_above(nh_part *p, chip *c, int i) {
    static const uint8_t hysteresis[] = {0, 9, 18, 27, 36, 45, 54, 63}; /* mV, DS table 73 */
    uint32_t csr = c->comp[i].csr;
    double plus = comp_pad(p, c, i, comp_has[i].plus[(csr & COMP_INPSEL) != 0]);
    double above = plus - comp_threshold(p, c, i);
    return c->comp[i].wants ? above + hysteresis[COMP_HYST(csr)] * 1e-3 : above;
}

/* --------------------------------------------------------------- registers */

static void comp_reset(nh_part *p, chip *c, int n) {
    (void)n;
    for (int i = 0; i < COMPARATORS; i++) /* who was told that it is high hears that it is low now */
        c->comp[i] = (comparator){.follows = NEVER, .told = c->comp[i].told};
    comp_look(p, c);
}

static uint32_t comp_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    if (reg / 4 >= COMPARATORS) {
        no_register(p, "COMP", reg);
        return 0;
    }
    const comparator *own = &c->comp[reg / 4];
    comp_look(p, c);
    return (own->csr | (own->high ? COMP_VALUE : 0)) >> 8 * (reg & 3) & lanes(bytes);
}

static void comp_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    int i = (int)reg / 4;
    if (i >= COMPARATORS) {
        no_register(p, "COMP", reg);
        return;
    }
    comparator *own = &c->comp[i];
    uint32_t old = own->csr;
    value = merged(old, value, reg & 3, bytes) & COMP_BITS;
    if (old & COMP_LOCK) {
        if (value != old)
            nh_fault(p, "COMP%d is locked until the next reset (RM 24.3.4)", i + 1);
        return;
    }
#ifndef CHIP_IS_BIG
    if (COMP_BLANKSEL(value) == 5)
        refuse(p, "TIM20, which this chip does not have, as the blanking source of a comparator");
#endif
    own->csr = value;
    if (value & ~old & COMP_SCALEN)
        for (int k = 0; k < COMPARATORS; k++)
            c->comp[k].scaled = c->now + COMP_SCALER_STARTS;
    if (value & ~old & COMP_EN) {
        own->ready = c->now + COMP_STARTS;
        if (COMP_INMSEL(value) < 4 && own->scaled > own->ready)
            own->ready = own->scaled;
    }
    if (!(value & COMP_EN)) {
        own->high = own->wants = false;
        own->follows = NEVER;
    }
    own->looked = c->now; /* another slope */
    for (int k = 0; ((value ^ old) & (COMP_EN | 7u << 19)) && k < TIMERS; k++)
        if (c->tim[k].clocked) { /* they have to know that somebody listens now */
            timer_sync(p, c, k);
            timer_plan(p, c, k);
        }
    comp_look(p, c);
}

static nh_out comp_drives(chip *c, int n, int signal) {
    return signal != SIG_OUT ? NH_Z : c->comp[n].told ? NH_HIGH : NH_LOW;
}

static const block_kind comp_kind = {.read = comp_read, .write = comp_write, .reset = comp_reset};
static const block_kind comp_pin_kind = {.out = comp_drives};
