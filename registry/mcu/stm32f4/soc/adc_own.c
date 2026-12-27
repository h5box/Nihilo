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

static void adc_partner(nh_part *p, chip *c, int n, int group) {
    (void)p;
    (void)c;
    (void)n;
    (void)group;
}

static void adc_shows(nh_part *p, chip *c, int n, int rank) {
    (void)p;
    (void)c;
    (void)n;
    (void)rank;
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
