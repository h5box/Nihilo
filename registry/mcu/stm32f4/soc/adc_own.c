/* adc_own.c - what the converters of an STM32F4 have of their own, for adc.c (RM chapter 13): what starts them, their
 * clock, the times that they take and the channels inside. */

/* DS table 67: tSTAB, and tlatr and tlat in clocks of the converters, of all three the longest. That a start by
 * software takes as long as one by a trigger is an assumption. */
static uint32_t adc_latency(int group) {
    return group == REGULAR ? 2 : 3;
}

static void check_adc_awake(nh_part *p, const chip *c, int n) {
    if (c->now < c->adc[n].steady)
        nh_fault(p, "a conversion of ADC%d starts less than 3 us after ADON was set (DS table 67, tSTAB)", n + 1);
}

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

static adc_trigger trigger_of(const adc *a, int group) {
    return adc_triggers[group][a->cr2 >> (group == REGULAR ? 24 : 16) & 15];
}

static const uint8_t adc_pads[ADCS][16] = {ADC_PADS}; /* pad + 1 of each channel */

static int adc_pad(int n, int channel) {
    return channel < 16 ? adc_pads[n][channel] - 1 : -1;
}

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

/* 13.13.5, in clocks */
static uint32_t sampling_clocks(const adc *a, int channel) {
    static const uint16_t clocks[] = {3, 15, 28, 56, 84, 112, 144, 480};
    return clocks[a->smpr[channel < 10] >> 3 * (channel % 10) & 7];
}

static bool inner_volts(nh_part *p, chip *c, int n, int channel, double *volts) {
    /* 13.10 and 13.11; DS tables 69, 71 and 72. The die is as warm as the air. */
    if (n == 0 && channel == 16 && (c->adc_ccr & TSVREFE))
        *volts = 0.76 + 0.0025 * (nh_ambient(p) - 25);
    else if (n == 0 && channel == 17 && (c->adc_ccr & TSVREFE))
        *volts = nh_stimulus(p, STIM_REFERENCE);
    else if (n == 0 && channel == 18 && (c->adc_ccr & VBATE))
        *volts = nh_volts(p, PIN_VBAT) / 2;
    else
        return false;
    return true;
}

static bool adds_up(const adc *a, int group) {
    (void)a;
    (void)group;
    return false;
}

static bool adds_another(adc *a, int group) {
    (void)a;
    (void)group;
    return false;
}

/* With fewer bits the thresholds are left-aligned; that is how the maker's library (LL) has it, the manual says
 * nothing. */
static uint32_t watched_code(const adc *a, int group) {
    (void)group;
    return a->code << (12 - adc_bits(a));
}

/* 13.9: ADC1 leads one or two others. Those that sample at the same time are here (13.9.1, 13.9.2 and both combined),
 * by MULTI in ADC_CCR without its highest bit, which says that there are three. */
enum { MULTI = 0x1f, TRIPLE = BIT(4), BOTH_GROUPS = 1, INJECTED_ONLY = 5, REGULAR_ONLY = 6 };
#define COMMON_DDS BIT(13)

static bool together(const chip *c, int group) {
    uint32_t mode = c->adc_ccr & MULTI & ~TRIPLE;
    return mode == BOTH_GROUPS || mode == (group == REGULAR ? REGULAR_ONLY : INJECTED_ONLY);
}

static int adcs_together(const chip *c) {
    return c->adc_ccr & TRIPLE ? 3 : 2;
}

/* ADC1 has started, and the others with it. */
static void adc_partner(nh_part *p, chip *c, int n, int group) {
    if (group == INJECTED && (c->adc_ccr & MULTI & ~TRIPLE) == REGULAR_ONLY && n < adcs_together(c))
        nh_fault(p, "ADC%d converts an injected group in the regular simultaneous mode (RM 13.9.2)", n + 1);
    if (n != 0 || !together(c, group))
        return;
    for (int i = 1; i < adcs_together(c); i++) {
        if (awaits(&c->adc[i], group))
            nh_fault(p, "ADC%d has a trigger of its own, but follows ADC1 (RM 13.9)", i + 1);
        adc_start(p, c, i, group);
    }
}

/* DMA in ADC_CCR: 0 if the converters have no common requests. */
static uint32_t common_dma(const chip *c) {
    return together(c, REGULAR) ? c->adc_ccr >> 14 & 3 : 0;
}

/* 13.9: after an overrun of one of them there are no more requests. */
static bool common_stands(const chip *c) {
    uint32_t flags = 0;
    for (int i = 0; i < adcs_together(c); i++)
        flags |= c->adc[i].sr;
    return c->adc_frozen || flags & OVR;
}

static bool adc_loses(chip *c, int n) {
    if (!common_dma(c) || !(c->adc_unread >> n & 1))
        return false;
    c->adc_unread = c->adc_turn = 0;
    return true;
}

static void adc_shows(nh_part *p, chip *c, int n, int rank) {
    uint32_t dma = common_dma(c), wanted = c->adc_ccr & TRIPLE ? 1 : 2;
    if (!dma || n >= adcs_together(c) || common_stands(c))
        return;
    if (dma == wanted)
        c->adc_unread |= (uint8_t)BIT(n);
    else if (n == 0 && rank == 0)
        nh_fault(p,
                 "DMA mode %u in ADC_CCR is not for %d converters that take their regular samples at the same time "
                 "(RM 13.9)",
                 (unsigned)dma, adcs_together(c));
}

/* One half-word for each of three converters in turn, or one word for two. All requests are those of ADC1. */
static void adc_requests(nh_part *p, chip *c, int n) {
    bool common = c->adc_ccr & TRIPLE ? c->adc_unread >> c->adc_turn & 1 : c->adc_unread == 3;
    if (n)
        dma_ask(p, c, ADC_REQUEST(n), c->adc[n].asks);
    dma_ask(p, c, ADC_REQUEST(0), c->adc[0].asks || (common && !common_stands(c)));
}

static void adc_all_moved(chip *c, int request) {
    if (request == ADC_REQUEST(0) && common_dma(c) && !(c->adc_ccr & COMMON_DDS))
        c->adc_frozen = true;
}

/* 13.13.17. That a result read here counts as read, and clears EOC, is taken from the register of each converter. */
static uint32_t common_data(nh_part *p, chip *c) {
    if (!together(c, REGULAR)) {
        nh_fault(p, "ADC_CDR is read, but the converters do not work together (RM 13.13.17)");
        return 0;
    }
    uint32_t value = c->adc[0].dr | c->adc[1].dr << 16, read = 3;
    if (c->adc_ccr & TRIPLE && common_dma(c) != 1) {
        refuse(p, "ADC_CDR of three converters without DMA mode 1");
        return 0;
    }
    if (c->adc_ccr & TRIPLE) {
        value = c->adc[c->adc_turn].dr;
        read = BIT(c->adc_turn);
        if (c->adc_unread & read)
            c->adc_turn = (uint8_t)((c->adc_turn + 1) % 3);
    }
    c->adc_unread &= (uint8_t)~read;
    for (int i = 0; i < ADCS; i++)
        if (read >> i & 1) {
            c->adc[i].sr &= ~EOC;
            adc_irqs(p, c, i);
        }
    return value;
}

static uint32_t *adc_register_more(adc *a, uint32_t reg, uint32_t *mask) {
    (void)a;
    (void)reg;
    (void)mask;
    return NULL;
}

static void write_cr2_more(nh_part *p, chip *c, int n, uint32_t old, uint32_t value) {
    (void)p;
    (void)c;
    (void)n;
    (void)old;
    (void)value;
}

static uint32_t adc_shown(const chip *c, const adc *a, uint32_t reg, uint32_t word, uint64_t *until) {
    (void)c;
    (void)a;
    (void)reg;
    (void)until;
    return word;
}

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
        return common_data(p, c) >> 8 * (reg & 3) & lanes(bytes);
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
    uint32_t mode = value & MULTI & ~TRIPLE, old = c->adc_ccr;
    if (mode == 2 || mode == 7 || mode == 9)
        refuse(p, "converters that take turns (interleaved or by alternate triggers, MULTI in ADC_CCR)");
    else if (value & MULTI && mode != BOTH_GROUPS && mode != INJECTED_ONLY && mode != REGULAR_ONLY)
        nh_fault(p, "MULTI in ADC_CCR is set to the reserved value 0x%02x (RM 13.13.16)", (unsigned)(value & MULTI));
    c->adc_ccr = value & 0x00c3ef1f;
    if ((old ^ value) & (MULTI | 3u << 14)) {
        c->adc_unread = c->adc_turn = 0;
        c->adc_frozen = false;
        adc_requests(p, c, 0);
    }
    for (int i = 0; i < ADCS; i++)
        adc_clock(p, c, i);
}

static void adc_common_reset(nh_part *p, chip *c, int n) {
    (void)n;
    c->adc_ccr = 0;
    c->adc_unread = c->adc_turn = 0;
    c->adc_frozen = false;
    adc_requests(p, c, 0);
}

static const block_kind adc_common_kind = {
    .read = adc_common_read, .write = adc_common_write, .reset = adc_common_reset};
