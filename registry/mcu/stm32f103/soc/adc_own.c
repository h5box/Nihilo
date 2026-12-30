/* adc_own.c - what the converters of an STM32F103 have of their own, for adc.c of the STM32F4 (RM chapter 11): how
 * ADC_CR2 starts and calibrates them, what triggers them, their clock, their times and the channels inside. What they
 * do together (DUALMOD) is refused. */

/* ADC_CR2, RM 11.12.3 */
#define ADC_CAL BIT(2)
#define ADC_RSTCAL BIT(3)
#define JEXTTRIG BIT(15)
#define EXTTRIG BIT(20)
#define JSWSTART BIT(21)
#define SWSTART BIT(22)
#define DUALMOD (15u << 16) /* ADC_CR1 */
enum { BY_SOFTWARE = 7 };   /* EXTSEL and JEXTSEL */

/* DS table 47: tlatr and tlat in clocks of the converters. That a start by software takes as long as one by a trigger
 * is an assumption. */
static uint32_t adc_latency(int group) {
    return group == REGULAR ? 2 : 3;
}

static void check_adc_awake(nh_part *p, const chip *c, int n) {
    if (c->now < c->adc[n].steady)
        nh_fault(p, "a conversion of ADC%d starts less than 1 us after ADON was set (DS table 47, tSTAB)", n + 1);
    if (c->cycle < c->adc[n].calibrates)
        nh_fault(p, "a conversion of ADC%d starts before its calibration is over (CAL in ADC_CR2, RM 11.4)", n + 1);
}

/* RM tables 62 and 63. The last one is the software, which no timer and no line of EXTI is. */
static const adc_trigger adc_triggers[2][8] = {
    {{1, 0}, {1, 1}, {1, 2}, {2, 1}, {3, TELLS_TRGO}, {4, 3}, {0, 11}, {0, 0xff}},
    {{1, TELLS_TRGO}, {1, 3}, {2, TELLS_TRGO}, {2, 0}, {3, 3}, {4, TELLS_TRGO}, {0, 15}, {0, 0xff}},
};

static uint32_t trigger_number(uint32_t cr2, int group) {
    return cr2 >> (group == REGULAR ? 17 : 12) & 7;
}

static adc_trigger trigger_of(const adc *a, int group) {
    return adc_triggers[group][trigger_number(a->cr2, group)];
}

/* RM 11.7: only rising edges */
static uint32_t trigger_polarity(const adc *a, int group) {
    return a->cr2 & (group == REGULAR ? EXTTRIG : JEXTTRIG) ? RISES : 0;
}

static const uint8_t adc_pads[ADCS][16] = {ADC_PADS}; /* pad + 1 of each channel */

static int adc_pad(int n, int channel) {
    return channel < 16 ? adc_pads[n][channel] - 1 : -1;
}

/* RM 11.3.2 and ADCPRE in RCC_CFGR: a period of the converters' clock in cycles of HCLK */
static uint32_t adc_cycles(const chip *c) {
    return bus_cycles(c, B_ADC1) * 2 * ((c->rcc.cfgr >> 14 & 3) + 1);
}

/* DS table 47, fADC */
static void check_adc_clock(nh_part *p, const chip *c) {
    double mhz = 1e9 / ((double)c->rcc.hclk * adc_cycles(c));
    if (mhz > 1.001 * 14 || mhz < 0.6)
        nh_fault(p, "the ADC runs at %.2f MHz, but 0.6 to 14 MHz are allowed (DS table 47; ADCPRE in RCC_CFGR)", mhz);
    if (nh_volts(p, PIN_VDDA) < 0.99 * 2.4)
        nh_fault(p, "the ADC needs 2.4 V at VDDA (DS table 47)");
}

/* RM 11.12.4, in clocks. A conversion is that much and 12.5 longer (RM 11.6); the half clock is counted here, so that
 * the sum is right and the voltage is taken half a clock late. */
static uint32_t sampling_clocks(const adc *a, int channel) {
    static const uint16_t clocks[] = {2, 8, 14, 29, 42, 56, 72, 240};
    return clocks[a->smpr[channel < 10] >> 3 * (channel % 10) & 7];
}

/* RM 11.10; DS tables 51 and 12. The die is as warm as the air. */
static bool inner_volts(nh_part *p, chip *c, int n, int channel, double *volts) {
    if (n == 0 && channel == 16 && (c->adc[0].cr2 & TSVREFE))
        *volts = 1.43 - 0.0043 * (nh_ambient(p) - 25);
    else if (n == 0 && channel == 17 && (c->adc[0].cr2 & TSVREFE))
        *volts = nh_stimulus(p, STIM_REFERENCE);
    else
        return false;
    return true;
}

/* Several samples for one result are not there. */
static bool adds_up(const adc *a, int group) {
    (void)a, (void)group;
    return false;
}

static bool adds_another(adc *a, int group) {
    (void)a, (void)group;
    return false;
}

static uint32_t watched_code(const adc *a, int group) {
    (void)group;
    return a->code;
}

/* Called when a group begins. */
static void adc_partner(nh_part *p, chip *c, int n, int group) {
    (void)n, (void)group;
    if (c->adc[0].cr1 & DUALMOD)
        refuse(p, "converters that work together (DUALMOD in ADC1_CR1)");
}

static bool adc_loses(chip *c, int n) {
    (void)c, (void)n;
    return false;
}

static void adc_shows(nh_part *p, chip *c, int n, int rank) {
    (void)p, (void)c, (void)n, (void)rank;
}

/* RM 11.8: only ADC1 has a request. */
static void adc_requests(nh_part *p, chip *c, int n) {
    if (n == 0)
        dma_ask(p, c, ADC_REQUEST(0), c->adc[0].asks);
}

static void adc_all_moved(chip *c, int request) {
    (void)c, (void)request;
}

static uint32_t *adc_register_more(adc *a, uint32_t reg, uint32_t *mask) {
    (void)a, (void)reg, (void)mask;
    return NULL;
}

static void write_cr2_more(nh_part *p, chip *c, int n, uint32_t old, uint32_t value) {
    (void)c, (void)old;
    if (n && value & ADC_DMA)
        nh_fault(p, "ADC2 has no request for DMA (RM 11.8), but DMA in its ADC_CR2 is set");
}

static uint32_t adc_shown(const chip *c, const adc *a, uint32_t reg, uint32_t word, uint64_t *until) {
    if (reg != ADC_CR2 || c->cycle >= a->calibrates)
        return word;
    *until = a->calibrates;
    return word | ADC_CAL;
}

/* RM 11.12.3. SWSTART and JSWSTART count only while they are the trigger that is chosen. */
static void start_by_software(nh_part *p, chip *c, int n, int group, uint32_t value) {
    uint32_t bit = group == REGULAR ? SWSTART : JSWSTART;
    if (!(value & bit))
        return;
    const char *name = group == REGULAR ? "SWSTART" : "JSWSTART", *j = group == REGULAR ? "" : "J";
    if (!(value & ADON))
        nh_fault(p, "ADC%d is started by %s while ADON = 0, and does nothing (RM 11.3.1)", n + 1, name);
    else if (trigger_number(value, group) != BY_SOFTWARE || !(value & (group == REGULAR ? EXTTRIG : JEXTTRIG)))
        nh_fault(p,
                 "ADC%d is started by %s, which does nothing unless %sEXTTRIG is set and %sEXTSEL is 111b (RM 11.12.3)",
                 n + 1, name, j, j);
    else
        adc_start(p, c, n, group);
}

/* RM 11.4 wants a calibration with ADON = 0, ST's own libraries make it with ADON = 1: both work here. DS table 47:
 * 83 clocks. What it corrects is not modelled, nor how long RSTCAL lasts. */
static void calibrate(nh_part *p, chip *c, int n) {
    adc *a = &c->adc[n];
    if (a->doing != RESTS)
        nh_fault(p, "ADC%d is calibrated while it converts (RM 11.4)", n + 1);
    check_adc_clock(p, c);
    a->calibrates = c->cycle + 83 * adc_cycles(c);
}

static void write_adc_cr2(nh_part *p, chip *c, int n, uint32_t value) {
    adc *a = &c->adc[n];
    uint32_t old = a->cr2;
    a->cr2 = value & ADC_CR2_BITS;
    if (!(value & ADON)) { /* RM 11.3.1 */
        a->left[REGULAR] = a->left[INJECTED] = a->rank[REGULAR] = a->rank[INJECTED] = 0;
        adc_next(p, c, n, false);
    } else if (!(old & ADON)) {
        a->steady = c->now + ADC_WAKES(c);
        a->checked = 0;
    }
    write_cr2_more(p, c, n, old, value);
    if (!(value & ADC_DMA))
        a->asks = false;
    if ((a->cr1 & JAUTO) && (value & JEXTTRIG))
        nh_fault(p, "the injected group of ADC%d has a trigger along with JAUTO (RM 11.3.9)", n + 1);
    if (value & ADC_CAL)
        calibrate(p, c, n);
    start_by_software(p, c, n, INJECTED, value);
    start_by_software(p, c, n, REGULAR, value);
    /* RM 11.12.3, ADON: written a second time, and nothing else changes with it */
    uint32_t actions = ADC_CAL | ADC_RSTCAL | SWSTART | JSWSTART;
    if (old & value & ADON && old == a->cr2 && !(value & actions))
        adc_start(p, c, n, REGULAR);
    adc_listens_anew(p, c);
}
