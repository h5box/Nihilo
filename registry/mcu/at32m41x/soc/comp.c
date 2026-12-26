/* comp.c - the two comparators, among the registers of SCFG (RM chapter 20, DS table 49).
 *
 * Their offset, 4 mV typically and 15 mV at the most, is left out. */

#define COMP_EN BIT(0)
#define CMP_SSEL(csr) ((csr) >> 2 & 3)
#define CMP_INVSEL(csr) ((csr) >> 4 & 7)
#define CMP_NINVSEL(csr) ((csr) >> 8 & 3)
#define CMP_P BIT(15)
#define CMP_HYST(csr) ((csr) >> 16 & 3)
#define CMP_BLANKING (0x7fu << 19)
#define CMP_VALUE BIT(30)
#define CMP_WP BIT(31)
#define CMP_BITS 0x83fb837du
#define CMP_RESET 0x120u
enum { CMP1_CTRLSTS = 0x30, CMP_FILTER = 4, CMP_HIGH = 8, CMP_LOW = 12, CMP_SPAN = 16 };

/* RM table 20-3 and 20.3: pads, or OF_DAC + the number of a converter */
typedef struct comp_traits {
    uint8_t block, line, plus[4], minus[8];
} comp_traits;
static const comp_traits comp_has[COMPARATORS] = {
    {B_CMP1, 21, {PA5, PA1, PA0, PB1}, {PA1, PB1, OF_DAC, OF_DAC + 1, PA4, PA5, PA0, PA2}},
    {B_CMP2, 22, {PA7, PA3, PA2, NO_PAD}, {NO_PAD, NO_PAD, OF_DAC, OF_DAC + 1, PA4, PA5, PA2, PA6}},
};

/* The references that blank a comparator, a bit of CMPBLANKING each */
typedef struct comp_blank {
    uint8_t block, channel;
} comp_blank;
static const comp_blank comp_blanking[7] = {{B_TMR1, 3}, {B_TMR1, 4}, {0, 0},     {B_TMR3, 2},
                                            {B_TMR9, 1}, {B_TMR9, 0}, {B_TMR4, 2}};

/* The references of timer n that blank some comparator */
static uint32_t comp_blanks(const chip *c, int n) {
    uint32_t channels = 0;
    for (int i = 0; i < COMPARATORS; i++)
        for (int k = 0; k < 7; k++)
            if (c->comp[i].csr & COMP_EN && c->comp[i].csr >> (19 + k) & 1 && k != 2 &&
                comp_blanking[k].block == traits[n].block)
                channels |= BIT(comp_blanking[k].channel);
    return channels;
}

static bool comp_blanked(const chip *c, int i) {
    for (int k = 0; k < 7; k++)
        for (int n = 0; c->comp[i].csr >> (19 + k) & 1 && k != 2 && n < TIMERS; n++)
            if (comp_blanking[k].block == traits[n].block && c->tim[n].clocked &&
                c->tim[n].refc >> comp_blanking[k].channel & 1)
                return true;
    return false;
}

/* What goes to pins, timers and EXINT. Figure 20-1 has the polarity behind the blanking. */
static bool comp_out(const chip *c, int i) {
    return (c->comp[i].high && !comp_blanked(c, i)) != ((c->comp[i].csr & CMP_P) != 0);
}

/* DS table 49, typical, and the filter: a level counts after so many periods of PCLK2 */
static nh_time comp_delay(const chip *c, int i) {
    static const uint16_t ns[] = {40, 100, 160, 400};
    const comparator *own = &c->comp[i];
    uint64_t filter = own->filter ? (own->wants ? own->pulse[0] : own->pulse[1]) + 1ull : 0;
    return ns[CMP_SSEL(own->csr)] * NH_NS + (nh_time)(filter * bus_cycles(c, B_SCFG) * c->rcc.hclk / 1000);
}

#define COMP_NAME "CMP"
#define COMP_CITE "RM 20.4"
#include "mcu/stm32/soc/comp_look.c"

static double comp_input(nh_part *p, chip *c, int i, int from) {
    if (from == NO_PAD) /* which comp_control() has complained about */
        return 0;
    return from >= OF_DAC ? dac_volts(p, c, from - OF_DAC) : comp_pad(p, c, i, from);
}

static double comp_above(nh_part *p, chip *c, int i) {
    static const uint8_t hysteresis[] = {0, 15, 30, 60}; /* mV, typical */
    const comparator *own = &c->comp[i];
    double above = comp_input(p, c, i, comp_has[i].plus[CMP_NINVSEL(own->csr)]) -
                   comp_input(p, c, i, comp_has[i].minus[CMP_INVSEL(own->csr)]);
    return own->wants ? above + hysteresis[CMP_HYST(own->csr)] * 1e-3 : above;
}

/* --------------------------------------------------------------- registers */

static void comp_reset(nh_part *p, chip *c) {
    for (int i = 0; i < COMPARATORS; i++) /* who was told that it is high hears that it is low now */
        c->comp[i] = (comparator){.csr = CMP_RESET, .follows = NEVER, .told = c->comp[i].told};
    comp_look(p, c);
}

static bool comp_owns(uint32_t reg) {
    return reg >= CMP1_CTRLSTS && reg < CMP1_CTRLSTS + COMPARATORS * CMP_SPAN;
}

static uint32_t comp_read(nh_part *p, chip *c, uint32_t reg) {
    const comparator *own = &c->comp[(reg - CMP1_CTRLSTS) / CMP_SPAN];
    switch ((reg - CMP1_CTRLSTS) % CMP_SPAN) {
    case CMP_FILTER:
        return own->filter;
    case CMP_HIGH:
        return own->pulse[0];
    case CMP_LOW:
        return own->pulse[1];
    default:
        comp_look(p, c);
        return own->csr | (own->csr & COMP_EN && comp_out(c, (int)(own - c->comp)) ? CMP_VALUE : 0);
    }
}

static void comp_control(nh_part *p, chip *c, int i, uint32_t value) {
    comparator *own = &c->comp[i];
    uint32_t old = own->csr;
    value &= CMP_BITS;
    if (old & CMP_WP) {
        if (value != old)
            nh_fault(p, "CMP%d is locked until the next reset (RM 20.4)", i + 1);
        return;
    }
    if (value & BIT(21))
        nh_fault(p, "CMP%d is blanked by a source that is reserved (CMPBLANKING, RM 20.6.1)", i + 1);
    if (value & COMP_EN &&
        (comp_has[i].plus[CMP_NINVSEL(value)] == NO_PAD || comp_has[i].minus[CMP_INVSEL(value)] == NO_PAD))
        nh_fault(p, "CMP%d has no such input as CMP%d_CTRLSTS chooses (RM table 20-3)", i + 1, i + 1);
    own->csr = value;
    if (value & ~old & COMP_EN) {
        static const uint16_t ns[] = {800, 1500, 2400, 5000};
        own->ready = c->now + ns[CMP_SSEL(value)] * NH_NS;
    }
    if (!(value & COMP_EN)) {
        own->high = own->wants = false;
        own->follows = NEVER;
    }
    own->looked = c->now; /* another slope */
    for (int k = 0; ((value ^ old) & (COMP_EN | CMP_BLANKING)) && k < TIMERS; k++)
        if (c->tim[k].clocked) { /* they have to know that somebody listens now */
            timer_sync(p, c, k);
            timer_plan(p, c, k);
        }
    comp_look(p, c);
}

static void comp_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    int i = (int)(reg - CMP1_CTRLSTS) / CMP_SPAN;
    comparator *own = &c->comp[i];
    switch ((reg - CMP1_CTRLSTS) % CMP_SPAN) {
    case CMP_FILTER:
        own->filter = value & 1;
        break;
    case CMP_HIGH:
        own->pulse[0] = value & 63;
        break;
    case CMP_LOW:
        own->pulse[1] = value & 63;
        break;
    default:
        comp_control(p, c, i, value);
    }
}

static nh_out comp_drives(chip *c, int n, int signal) {
    return signal != SIG_OUT ? NH_Z : c->comp[n].told ? NH_HIGH : NH_LOW;
}
static const block_kind comp_pin_kind = {.out = comp_drives};
