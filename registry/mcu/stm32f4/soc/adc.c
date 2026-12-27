/* adc.c - the 12-bit converters (RM chapter 13), each for itself: the dual and triple modes are not modelled.
 *
 * Every step of a conversion ends in a cycle of HCLK, because the clock of the converters is made from
 * that of their bus. The voltage is taken at the end of the sampling time, as if the source had charged
 * the capacitor completely by then. */

enum {
    ADC_SR = 0x00,
    ADC_CR1 = 0x04,
    ADC_CR2 = 0x08,
    ADC_SMPR1 = 0x0c,
    ADC_SMPR2 = 0x10,
    ADC_JOFR1 = 0x14,
    ADC_JOFR4 = 0x20,
    ADC_HTR = 0x24,
    ADC_LTR = 0x28,
    ADC_SQR1 = 0x2c,
    ADC_SQR3 = 0x34,
    ADC_JSQR = 0x38,
    ADC_JDR1 = 0x3c,
    ADC_JDR4 = 0x48,
    ADC_DR = 0x4c,
};
/* SR */
#define AWD BIT(0)
#define EOC BIT(1)
#define JEOC BIT(2)
#define JSTRT BIT(3)
#define STRT BIT(4)
#define OVR BIT(5)
/* CR1 */
#define EOCIE BIT(5)
#define AWDIE BIT(6)
#define JEOCIE BIT(7)
#define SCAN BIT(8)
#define AWDSGL BIT(9)
#define JAUTO BIT(10)
#define DISCEN BIT(11)
#define JDISCEN BIT(12)
#define JAWDEN BIT(22)
#define AWDEN BIT(23)
#define OVRIE BIT(26)
/* CR2 */
#define ADON BIT(0)
#define CONT BIT(1)
#define ADC_DMA BIT(8)
#define DDS BIT(9)
#define EOCS BIT(10)
#define ALIGN BIT(11)
#define JSWSTART BIT(22)
#define SWSTART BIT(30)
/* The common CCR */
#define VBATE BIT(22)
#define TSVREFE BIT(23)

/* `doing`; the first two are the groups. */
enum { REGULAR, INJECTED, RESTS };
/* DS table 67: tSTAB, and tlatr and tlat in clocks of the converters, of all three the longest. That a start by
 * software takes as long as one by a trigger is an assumption. */
#define ADC_WAKES (3 * NH_US)
static const uint8_t latencies[] = {[REGULAR] = 2, [INJECTED] = 3};

typedef struct adc_trigger {
    uint8_t timer; /* 0 for the line of EXTI */
    uint8_t what;  /* what it tells, or the number of the line */
} adc_trigger;
/* Tables 69 and 70 */
static const adc_trigger adc_triggers[2][16] = {
    {{1, 0},
     {1, 1},
     {1, 2},
     {2, 1},
     {2, 2},
     {2, 3},
     {2, TELLS_TRGO},
     {3, 0},
     {3, TELLS_TRGO},
     {4, 3},
     {5, 0},
     {5, 1},
     {5, 2},
     {8, 0},
     {8, TELLS_TRGO},
     {0, 11}},
    {{1, 3},
     {1, TELLS_TRGO},
     {2, 0},
     {2, TELLS_TRGO},
     {3, 1},
     {3, 3},
     {4, 0},
     {4, 1},
     {4, 2},
     {4, TELLS_TRGO},
     {5, 3},
     {5, TELLS_TRGO},
     {8, 1},
     {8, 2},
     {8, 3},
     {0, 15}},
};
static const uint8_t adc_pads[ADCS][16] = {ADC_PADS}; /* pad + 1 of each channel */

/* ------------------------------------------------------------------ clock */

/* 13.3.2 and ADCPRE: a period of the converters' clock in cycles of HCLK */
static uint32_t adc_cycles(const chip *c) {
    return bus_cycles(c, B_ADC1) * 2 * ((c->adc_ccr >> 16 & 3) + 1);
}

/* DS table 67, fADC */
static void check_adc_clock(nh_part *p, const chip *c) {
    double mhz = 1e9 / ((double)c->rcc.hclk * adc_cycles(c)), most = nh_volts(p, PIN_VDDA) >= 2.4 ? 36 : 18;
    if (mhz > 1.001 * most || mhz < 0.6)
        nh_fault(p, "the ADC runs at %.2f MHz, but 0.6 to %.0f MHz are allowed here (DS table 67)", mhz, most);
}

static void adc_irqs(nh_part *p, chip *c, int n) {
    const adc *a = &c->adc[n];
    irq_share(p, c, IRQ_ADC, n,
              ((a->sr & EOC) && (a->cr1 & EOCIE)) || ((a->sr & JEOC) && (a->cr1 & JEOCIE)) ||
                  ((a->sr & AWD) && (a->cr1 & AWDIE)) || ((a->sr & OVR) && (a->cr1 & OVRIE)));
    dma_ask(p, c, REQ_ADC1 + n, a->asks);
}

/* ----------------------------------------------------------------- groups */

/* 13.3.8: without SCAN only the first of a group is converted. */
static int group_length(const adc *a, int group) {
    if (!(a->cr1 & SCAN))
        return 1;
    return (int)(group == REGULAR ? a->sqr[0] >> 20 & 15 : a->jsqr >> 20 & 3) + 1;
}

/* 13.13.12: a shorter injected sequence is the end of the register. */
static int channel_of(const adc *a, int group, int rank) {
    if (group == INJECTED)
        return a->jsqr >> 5 * (3 - (int)(a->jsqr >> 20 & 3) + rank) & 31;
    return a->sqr[2 - rank / 6] >> 5 * (rank % 6) & 31;
}

/* 13.13.5, in clocks */
static uint32_t sampling_clocks(const adc *a, int channel) {
    static const uint16_t clocks[] = {3, 15, 28, 56, 84, 112, 144, 480};
    return clocks[a->smpr[channel < 10] >> 3 * (channel % 10) & 7];
}

static int adc_bits(const adc *a) {
    return 12 - 2 * (int)(a->cr1 >> 24 & 3);
}

/* A voltage that is so much more than the highest a converter tells is no rounding of a divider. */
#define ABOVE_RANGE 1.02

static double channel_volts(nh_part *p, chip *c, int n, int channel) {
    int pad = channel < 16 ? adc_pads[n][channel] - 1 : -1;
    if (pad >= 0 && bonded(c, pad)) {
        /* RM 8.3.12 says what analog mode switches off, a buffer, an output and a pull, and nowhere that a converter
         * needs that. What they do to the voltage of the net is in it already. */
        if (pad_mode(c, pad) != MODE_ANALOG && !(c->adc[n].digital & BIT(channel))) {
            c->adc[n].digital |= BIT(channel);
            nh_note(p,
                    PAD_FORMAT
                    " is converted, but it is not in analog mode: its pull and output work against what is measured",
                    PAD_NAME(pad));
        }
        double volts = nh_volts(p, c->pin_of[pad]), most = nh_volts(p, PIN_VDDA);
        if (volts > ABOVE_RANGE * most)
            nh_note_once(p, PAD_FORMAT " has %.2f V, but its converter reads %.2f V at most", PAD_NAME(pad), volts,
                         most);
        return volts;
    }
    /* 13.10 and 13.11; DS tables 69, 71 and 72. The die is as warm as the air. */
    if (n == 0 && channel == 16 && (c->adc_ccr & TSVREFE))
        return 0.76 + 0.0025 * (nh_ambient(p) - 25);
    if (n == 0 && channel == 17 && (c->adc_ccr & TSVREFE))
        return nh_stimulus(p, STIM_REFERENCE);
    if (n == 0 && channel == 18 && (c->adc_ccr & VBATE))
        return nh_volts(p, PIN_VBAT) / 2;
    nh_fault(p, "ADC%d converts channel %d, which leads nowhere on this chip as it is set up", n + 1, channel);
    return 0;
}

/* The input is taken now. The reference of this package is its analog supply (DS 6.3.21). */
static void take_sample(nh_part *p, chip *c, int n, int channel) {
    double code = channel_volts(p, c, n, channel) / nh_volts(p, PIN_VDDA) * 4096 + 0.5;
    uint32_t whole = code <= 0 || !(code == code) ? 0 : code >= 4095 ? 4095 : (uint32_t)code;
    int pad = channel < 16 ? adc_pads[n][channel] - 1 : -1, off = 12 - adc_bits(&c->adc[n]);
    c->adc[n].code =
        nh_converted(p, pad >= 0 && bonded(c, pad) ? c->pin_of[pad] : PIN_VDDA, whole >> off, 4095u >> off);
}

static void convert(nh_part *p, chip *c, int n, int group, uint32_t latency) {
    adc *a = &c->adc[n];
    if (latency) {
        a->begun = c->cycle;
        /* Once for each clock and each ADON: a supply that breaks down is no mistake of the program. */
        if (a->checked != a->period)
            check_adc_clock(p, c);
        a->checked = a->period;
    }
    if (!a->rank[group])
        a->sr |= group == REGULAR ? STRT : JSTRT;
    a->doing = (uint8_t)group;
    a->sampled = false;
    a->begun += (latency + sampling_clocks(a, channel_of(a, group, a->rank[group]))) * adc_cycles(c);
    wait_cycle(c, WAIT_ADC1 + n, a->begun);
}

/* Takes up what has been left over: injected conversions go first. */
static void adc_next(nh_part *p, chip *c, int n, bool anew) {
    adc *a = &c->adc[n];
    int group = a->left[INJECTED] ? INJECTED : a->left[REGULAR] ? REGULAR : RESTS;
    a->doing = (uint8_t)group;
    if (group == RESTS)
        wait_cycle(c, WAIT_ADC1 + n, NEVER);
    else
        convert(p, c, n, group, anew ? latencies[group] : 0);
}

/* Starts a group, or in discontinuous mode its next part (13.3.10). While a group is under way another start
 * of it does nothing; 13.8.1: after an overrun nothing does until the flag is cleared. */
static void adc_start(nh_part *p, chip *c, int n, int group) {
    adc *a = &c->adc[n];
    if (!(a->cr2 & ADON) || a->left[group] || (group == REGULAR && (a->sr & OVR)))
        return;
    if (c->now < a->steady)
        nh_fault(p, "a conversion of ADC%d starts less than 3 us after ADON was set (DS table 67, tSTAB)", n + 1);
    int left = group_length(a, group) - a->rank[group];
    if (a->cr1 & (group == REGULAR ? DISCEN : JDISCEN)) {
        int part = group == REGULAR ? (int)(a->cr1 >> 13 & 7) + 1 : 1;
        left = left < part ? left : part;
    }
    a->left[group] = (uint8_t)left;
    /* 13.3.9: an injected group resets a regular conversion, which is done again after it. */
    if (a->doing == RESTS || (group == INJECTED && a->doing == REGULAR))
        adc_next(p, c, n, true);
}

static uint32_t trigger_polarity(const adc *a, int group) {
    return a->cr2 >> (group == REGULAR ? 28 : 20) & 3;
}

static adc_trigger trigger_of(const adc *a, int group) {
    return adc_triggers[group][a->cr2 >> (group == REGULAR ? 24 : 16) & 15];
}

/* Whether a group hears its trigger */
static bool awaits(const adc *a, int group) {
    return (a->cr2 & ADON) && trigger_polarity(a, group);
}

static void adc_hears(nh_part *p, chip *c, int timer, int what, uint32_t edges) {
    for (int n = 0; n < ADCS; n++)
        for (int group = INJECTED; group >= REGULAR; group--) {
            const adc *a = &c->adc[n];
            adc_trigger from = trigger_of(a, group);
            if (awaits(a, group) && from.timer == timer + 1 && from.what == what &&
                (edges & trigger_polarity(a, group))) {
                adc_start(p, c, n, group);
                adc_irqs(p, c, n);
            }
        }
}

/* What a timer tells that starts conversions */
static uint32_t adc_listens(const chip *c, int timer) {
    uint32_t what = 0;
    for (int n = 0; n < ADCS; n++)
        for (int group = REGULAR; group <= INJECTED; group++) {
            adc_trigger from = trigger_of(&c->adc[n], group);
            if (awaits(&c->adc[n], group) && from.timer == timer + 1)
                what |= BIT(from.what);
        }
    return what;
}

/* A line of EXTI has seen its edge: a pulse, so that the polarity does not matter. */
static void adc_line(nh_part *p, chip *c, int line) {
    for (int n = 0; n < ADCS; n++)
        for (int group = INJECTED; group >= REGULAR; group--) {
            adc_trigger from = trigger_of(&c->adc[n], group);
            if (awaits(&c->adc[n], group) && !from.timer && from.what == line) {
                adc_start(p, c, n, group);
                adc_irqs(p, c, n);
            }
        }
}

/* The timers have to know that somebody listens to them now. */
static void adc_listens_anew(nh_part *p, chip *c) {
    for (int i = 0; i < TIMERS; i++) {
        if (!c->tim[i].clocked)
            continue;
        timer_sync(p, c, i);
        timer_plan(p, c, i);
    }
}

/* A group begins from its first conversion again if it is under way, or is given up. */
static void group_again(nh_part *p, chip *c, int n, int group, bool goes_on) {
    adc *a = &c->adc[n];
    bool busy = a->left[group];
    a->rank[group] = 0;
    a->left[group] = busy && goes_on ? (uint8_t)group_length(a, group) : 0;
    if (a->doing == group)
        adc_next(p, c, n, true);
}

/* ---------------------------------------------------------------- results */

/* Figures 48 to 50 */
static uint32_t adc_result(const adc *a, int group, int rank) {
    int32_t value = (int32_t)a->code - (group == INJECTED ? (int32_t)a->jofr[rank] : 0);
    int bits = adc_bits(a) == 6 ? 8 : 16;
    if (a->cr2 & ALIGN)
        value *= 1 << (bits - adc_bits(a) - (group == INJECTED));
    return (uint32_t)value & 0xffff;
}

/* 13.3.7. With fewer bits the thresholds are left-aligned; that is how the maker's library (LL) has it, the
 * manual says nothing. */
static void watch_level(adc *a, int group, int channel) {
    uint32_t value = a->code << (12 - adc_bits(a));
    if (!(a->cr1 & (group == REGULAR ? AWDEN : JAWDEN)) || ((a->cr1 & AWDSGL) && (int)(a->cr1 & 31) != channel))
        return;
    if (value > a->htr || value < a->ltr)
        a->sr |= AWD;
}

static void regular_over(nh_part *p, chip *c, int n, uint32_t result) {
    adc *a = &c->adc[n];
    bool last = a->rank[REGULAR] >= group_length(a, REGULAR), dma = (a->cr2 & ADC_DMA) && !a->frozen;
    /* 13.8.1 and 13.8.2: with DMA or EOCS a result that nobody has read counts as lost. The older one
     * stays, and no conversion goes on. */
    if ((dma && a->asks) || ((a->cr2 & EOCS) && (a->sr & EOC))) {
        a->sr |= OVR;
        a->asks = false;
        a->rank[REGULAR] = a->left[REGULAR] = 0;
        return;
    }
    a->dr = result;
    a->asks = dma;
    if (last || (a->cr2 & EOCS))
        a->sr |= EOC;
    if (!last)
        return;
    a->rank[REGULAR] = 0;
    if (a->cr1 & JAUTO) {
        a->rank[INJECTED] = 0;
        a->left[INJECTED] = (uint8_t)group_length(a, INJECTED);
    }
    if ((a->cr2 & CONT) && !(a->cr1 & DISCEN)) /* 13.3.10: "no rollover occurs" */
        a->left[REGULAR] = (uint8_t)group_length(a, REGULAR);
    (void)p;
}

static void conversion_over(nh_part *p, chip *c, int n) {
    adc *a = &c->adc[n];
    int group = a->doing, rank = a->rank[group]++;
    uint32_t result = adc_result(a, group, rank);
    a->left[group]--;
    watch_level(a, group, channel_of(a, group, rank));
    if (group == REGULAR) {
        regular_over(p, c, n, result);
    } else {
        a->jdr[rank] = result;
        if (a->rank[INJECTED] >= group_length(a, INJECTED)) {
            a->rank[INJECTED] = 0;
            a->sr |= JEOC;
        }
    }
    adc_next(p, c, n, false);
}

/* 13.8.1: with DDS clear the converter asks no more after the last transfer, until DMA is set anew. */
static void adc_moved(nh_part *p, chip *c, int request) {
    (void)p;
    int n = request - REQ_ADC1;
    if (n >= 0 && n < ADCS && !(c->adc[n].cr2 & DDS))
        c->adc[n].frozen = true;
}

static void adc_due(nh_part *p, chip *c, int n) {
    adc *a = &c->adc[n];
    if (!a->sampled) {
        a->sampled = true;
        take_sample(p, c, n, channel_of(a, a->doing, a->rank[a->doing]));
        a->begun += (uint32_t)adc_bits(a) * adc_cycles(c);
        wait_cycle(c, WAIT_ADC1 + n, a->begun);
    } else {
        conversion_over(p, c, n);
    }
    adc_irqs(p, c, n);
}

/* -------------------------------------------------------------- registers */

static void adc_reset(nh_part *p, chip *c, int n) {
    c->adc[n] = (adc){.htr = 0xfff, .doing = RESTS};
    wait_cycle(c, WAIT_ADC1 + n, NEVER);
    adc_irqs(p, c, n);
}

static void adc_clock(nh_part *p, chip *c, int n) {
    adc *a = &c->adc[n];
    uint64_t period = block_on(c, B_ADC1 + n) ? c->rcc.hclk * adc_cycles(c) : 0;
    if (a->doing != RESTS && a->period != period)
        nh_fault(p, "the clock of ADC%d changes while it is at work", n + 1);
    a->period = period;
}

static uint32_t *adc_register(adc *a, uint32_t reg) {
    if (reg >= ADC_JOFR1 && reg <= ADC_JOFR4)
        return &a->jofr[(reg - ADC_JOFR1) / 4];
    if (reg >= ADC_SQR1 && reg <= ADC_SQR3)
        return &a->sqr[(reg - ADC_SQR1) / 4];
    if (reg >= ADC_JDR1 && reg <= ADC_JDR4)
        return &a->jdr[(reg - ADC_JDR1) / 4];
    switch (reg) {
    case ADC_SR:
        return &a->sr;
    case ADC_CR1:
        return &a->cr1;
    case ADC_CR2:
        return &a->cr2;
    case ADC_SMPR1:
        return &a->smpr[0];
    case ADC_SMPR2:
        return &a->smpr[1];
    case ADC_HTR:
        return &a->htr;
    case ADC_LTR:
        return &a->ltr;
    case ADC_JSQR:
        return &a->jsqr;
    case ADC_DR:
        return &a->dr;
    }
    return NULL;
}

static uint32_t adc_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    adc *a = &c->adc[n];
    uint32_t word = reg & ~3u;
    const uint32_t *from = adc_register(a, word);
    if (!from) {
        no_register(p, blocks[B_ADC1 + n].name, reg);
        return 0;
    }
    if (word != ADC_DR) {
        stays(p, c, NEVER);
    } else if ((a->sr & EOC) || a->asks) {
        a->sr &= ~EOC;
        a->asks = false;
        adc_irqs(p, c, n);
    }
    return *from >> 8 * (reg & 3) & lanes(bytes);
}

static void write_adc_cr1(nh_part *p, adc *a, int n, uint32_t value) {
    if ((value & JAUTO) && (value & (DISCEN | JDISCEN)))
        nh_fault(p, "JAUTO of ADC%d goes with no discontinuous mode (RM 13.3.10)", n + 1);
    if ((value & DISCEN) && (value & JDISCEN))
        nh_fault(p, "ADC%d has both groups in discontinuous mode (RM 13.3.10)", n + 1);
    a->cr1 = value & 0x07c0ffff;
}

static void write_adc_cr2(nh_part *p, chip *c, int n, uint32_t value) {
    adc *a = &c->adc[n];
    uint32_t old = a->cr2;
    a->cr2 = value & 0x3f3f0f03;
    if (!(value & ADON)) { /* 13.3.1 */
        a->left[REGULAR] = a->left[INJECTED] = a->rank[REGULAR] = a->rank[INJECTED] = 0;
        adc_next(p, c, n, false);
    } else if (!(old & ADON)) {
        a->steady = c->now + ADC_WAKES;
        a->checked = 0;
    }
    if (!(value & ADC_DMA))
        a->asks = false;
    if (value & ~old & ADC_DMA)
        a->frozen = false;
    if ((value & (SWSTART | JSWSTART)) && !(value & ADON))
        nh_fault(p, "ADC%d is started while ADON = 0, and does nothing (RM 13.13.3)", n + 1);
    if ((a->cr1 & JAUTO) && (value & (JSWSTART | 3u << 20)))
        nh_fault(p, "the injected group of ADC%d is started or has a trigger along with JAUTO (RM 13.3.9)", n + 1);
    if (value & JSWSTART)
        adc_start(p, c, n, INJECTED);
    if (value & SWSTART)
        adc_start(p, c, n, REGULAR);
    adc_listens_anew(p, c);
}

static void adc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    adc *a = &c->adc[n];
    uint32_t word = reg & ~3u, *to = adc_register(a, word);
    if (!to) {
        no_register(p, blocks[B_ADC1 + n].name, reg);
        return;
    }
    value = merged(word == ADC_SR ? ~0u : *to, value, reg & 3, bytes);
    switch (word) {
    case ADC_SR: /* the flags are cleared by zeros. */
        a->sr &= value;
        break;
    case ADC_CR1:
        write_adc_cr1(p, a, n, value);
        break;
    case ADC_CR2:
        write_adc_cr2(p, c, n, value);
        break;
    case ADC_DR:
    case ADC_JDR1:
    case ADC_JDR1 + 4:
    case ADC_JDR1 + 8:
    case ADC_JDR4:
        break; /* read-only */
    case ADC_SQR1:
    case ADC_SQR1 + 4:
    case ADC_SQR3: /* 13.3.3: what is under way starts anew with the new sequence. */
        *to = value & (word == ADC_SQR1 ? 0x00ffffff : 0x3fffffff);
        group_again(p, c, n, REGULAR, true);
        break;
    case ADC_JSQR:
        a->jsqr = value & 0x003fffff;
        group_again(p, c, n, INJECTED, true);
        break;
    default:
        *to = value & (word == ADC_SMPR1 ? 0x07ffffff : word == ADC_SMPR2 ? 0x3fffffff : 0xfff);
    }
    adc_irqs(p, c, n);
}

static const block_kind adc_kind = {.read = adc_read, .write = adc_write, .reset = adc_reset, .clock = adc_clock};

/* ------------------------------------------------------- common registers */

enum { ADC_CSR = 0x00, ADC_CCR = 0x04, ADC_CDR = 0x08 };

static uint32_t adc_common_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u, value = 0;
    if (word == ADC_CSR)
        value = c->adc[0].sr | c->adc[1].sr << 8 | c->adc[2].sr << 16;
    else if (word == ADC_CCR)
        value = c->adc_ccr;
    else if (word == ADC_CDR)
        refuse(p, "the common data register of the converters (ADC_CDR)");
    else
        no_register(p, "ADC", reg + 0x300);
    stays(p, c, NEVER);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void adc_common_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    if (word != ADC_CCR) {
        if (word != ADC_CSR && word != ADC_CDR)
            no_register(p, "ADC", reg + 0x300);
        return;
    }
    value = merged(c->adc_ccr, value, reg & 3, bytes);
    /* 13.13.16: with MULTI = 0 each converter works for itself, and DELAY, DDS and DMA say nothing. */
    if (value & 0x1f)
        refuse(p, "converters that work together (MULTI in ADC_CCR)");
    c->adc_ccr = value & 0x00c3ef1f;
    for (int i = 0; i < ADCS; i++)
        adc_clock(p, c, i);
}

static void adc_common_reset(nh_part *p, chip *c, int n) {
    (void)p;
    (void)n;
    c->adc_ccr = 0;
}

static const block_kind adc_common_kind = {
    .read = adc_common_read, .write = adc_common_write, .reset = adc_common_reset};
