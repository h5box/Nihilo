/* adc_own.c - what the converters of an AT32M41x have of their own, for registry/mcu/stm32f4/soc/adc.c (RM chapter 18):
 * more channels and triggers, RDY, calibration, abort, oversampling, a register for each result, and both of them
 * working together. */

/* Clocks that a calibration takes. No document of Artery says it: as long as that of an STM32F103 (DS5319 table 46), an
 * estimate. */
enum { CALIBRATES = 83 };

/* CTRL2 */
#define ADCAL BIT(2)
#define ADCALINIT BIT(3)
#define ADABRT BIT(4)
/* STS */
#define RDY BIT(6)
/* OVSP */
#define OOSEN BIT(0)
#define POSEN BIT(1)
#define OOSTREN BIT(9)
#define OOSRSEL BIT(10)

/* RM table 18-2: a timer by its place in TIMER_LIST, from 1 on, and 0 for a line of EXINT */
enum { T1 = 1, T3, T4, T6, T7, T9, T_NONE = 255 };
#define NO_TRIGGER                                                                                                     \
    { T_NONE, 0 }
static const adc_trigger adc_triggers[2][32] = {
    [REGULAR] = {{T1, 0},          {T1, 1},    {T1, 2},          {T9, 1},          NO_TRIGGER,        NO_TRIGGER,
                 {T9, TELLS_TRGO}, {T3, 0},    {T3, TELLS_TRGO}, {T4, 3},          NO_TRIGGER,        NO_TRIGGER,
                 NO_TRIGGER,       {T1, 3},    NO_TRIGGER,       {0, 11},          NO_TRIGGER,        NO_TRIGGER,
                 NO_TRIGGER,       NO_TRIGGER, NO_TRIGGER,       NO_TRIGGER,       {T1, TELLS_TRGO2}, {T4, TELLS_TRGO},
                 {T6, TELLS_TRGO}, {T3, 3},    {T4, 0},          {T1, TELLS_TRGO}, {T9, 0},           NO_TRIGGER,
                 {T7, TELLS_TRGO}, NO_TRIGGER},
    [INJECTED] = {{T1, 3},          {T1, TELLS_TRGO},  {T9, 0},    {T9, TELLS_TRGO}, {T3, 1},    {T3, 3},
                  {T4, 0},          {T4, 1},           {T4, 2},    {T4, TELLS_TRGO}, NO_TRIGGER, NO_TRIGGER,
                  {T1, 1},          NO_TRIGGER,        NO_TRIGGER, {0, 15},          NO_TRIGGER, NO_TRIGGER,
                  NO_TRIGGER,       {T1, TELLS_TRGO2}, NO_TRIGGER, NO_TRIGGER,       {T3, 2},    {T3, TELLS_TRGO},
                  {T3, 0},          {T6, TELLS_TRGO},  {T4, 3},    {T1, 2},          NO_TRIGGER, NO_TRIGGER,
                  {T7, TELLS_TRGO}, NO_TRIGGER},
};

static adc_trigger trigger_of(const adc *a, int group) {
    uint32_t code =
        group == REGULAR ? (a->cr2 >> 24 & 15) | (a->cr2 >> 27 & 16) : (a->cr2 >> 16 & 15) | (a->cr2 >> 19 & 16);
    return adc_triggers[group][code];
}

/* RM table 18-1 */
static int adc_pad(int n, int channel) {
    static const uint8_t pads[ADCS][27] = {
        {[0] = PA0 + 1,
         [2] = PA2 + 1,
         [4] = PA4 + 1,
         [6] = PA6 + 1,
         [9] = PB1 + 1,
         [11] = PB11 + 1,
         [12] = PB12 + 1,
         [14] = PB14 + 1,
         [15] = PB15 + 1,
         [23] = PF9 + 1,
         [24] = PF10 + 1,
         [26] = PF12 + 1},
        {PA0 + 1, PA1 + 1, PA2 + 1, PA3 + 1, PA4 + 1, PA5 + 1, PA6 + 1, PA7 + 1, PB0 + 1, PB1 + 1, PB2 + 1, PB11 + 1,
         PB12 + 1, 0, PB14 + 1},
    };
    return channel < 27 ? pads[n][channel] - 1 : -1;
}

/* RM 18.6.18, ADCDIV */
static uint32_t adc_cycles(const chip *c) {
    return (c->adc_ccr >> 16 & 15) + 2;
}

/* DS table 42 and RM 18.4.2.1 */
static void check_adc_clock(nh_part *p, const chip *c) {
    double mhz = 1e9 / ((double)c->rcc.hclk * adc_cycles(c));
    if (mhz > 35 * 1.001 || mhz < 0.6)
        nh_fault(p, "the ADC runs at %.2f MHz, but 0.6 to 35 MHz are allowed (ADCDIV in ADC_CCTRL, DS table 42)", mhz);
    if (adc_cycles(c) < bus_cycles(c, B_ADC1))
        nh_fault(p, "the ADC runs at %.2f MHz, which is more than PCLK2 (ADCDIV in ADC_CCTRL, RM 18.4.2.1)", mhz);
}

/* DS table 42: tlatr */
static uint32_t adc_latency(int group) {
    (void)group;
    return 2;
}

/* RM 18.6.4, with the half clock that a conversion takes beside its bits (RM 18.4.2.3) */
static uint32_t sampling_clocks(const adc *a, int channel) {
    static const uint8_t clocks[] = {2, 8, 14, 29, 42, 56, 72, 240};
    uint32_t times = channel >= 20 ? a->smpr3 : a->smpr[channel < 10];
    return clocks[times >> 3 * (channel % 10) & 7];
}

static void check_adc_awake(nh_part *p, const chip *c, int n) {
    if (c->now < c->adc[n].steady)
        nh_fault(p, "a conversion of ADC%d starts before RDY in ADC_STS is set (RM 18.4.2.1)", n + 1);
    else if (c->now < c->adc[n].calibrates)
        nh_fault(p, "a conversion of ADC%d starts while its calibration runs (ADCAL in ADC_CTRL2)", n + 1);
}

/* RM table 18-1; DS tables 46 and 47. The die is as warm as the air. */
static bool inner_volts(nh_part *p, chip *c, int n, int channel, double *volts) {
    if (n == 0 && channel == 16 && (c->adc_ccr & TSVREFE))
        *volts = 1.28 - 0.00425 * (nh_ambient(p) - 25);
    else if (n == 0 && channel == 17 && (c->adc_ccr & TSVREFE))
        *volts = nh_stimulus(p, STIM_REFERENCE);
    else if (n == 1 && channel == 16)
        *volts = nh_volts(p, PIN_VDDA);
    else if (n == 1 && channel == 17)
        *volts = 0;
    else if (channel >= 19 && channel < (n == 0 ? 23 : 21)) /* RM table 21-2 */
        *volts = op_volts(p, c, channel - 19);
    else
        return false;
    return true;
}

/* ----------------------------------------------------------- oversampling */

static bool adds_up(const adc *a, int group) {
    return a->ovsp & (group == REGULAR ? OOSEN : POSEN);
}

/* RM 18.4.6: the sum, shifted right and rounded as table 18-3 has it, of which 16 bits are kept */
static bool adds_another(adc *a, int group) {
    if (!adds_up(a, group))
        return false;
    uint32_t shift = a->ovsp >> 5 & 15;
    a->sum[group] += a->code;
    if (++a->taken[group] < 2u << (a->ovsp >> 2 & 7))
        return true;
    a->code = (a->sum[group] + (shift ? BIT(shift - 1) : 0)) >> shift & 0xffff;
    a->sum[group] = a->taken[group] = 0;
    return false;
}

/* RM 18.4.8: the thresholds are right-aligned, and with oversampling they have 16 bits. */
static uint32_t watched_code(const adc *a, int group) {
    (void)group;
    return a->code;
}

/* ------------------------------------------------------------- both of them */

static bool together(const chip *c, int group) {
    uint32_t mode = c->adc_ccr & 31;
    return mode == 1 || mode == (group == REGULAR ? 6 : 5);
}

/* RM 18.5.2: the start of a group of ADC1 is that of ADC2, too. */
static void adc_partner(nh_part *p, chip *c, int n, int group) {
    adc *a = &c->adc[n];
    a->sum[group] = a->taken[group] = 0;
    if (group == INJECTED && (a->ovsp & OOSRSEL))
        a->sum[REGULAR] = a->taken[REGULAR] = 0;
    if (n != 0 || !together(c, group))
        return;
    if (trigger_polarity(&c->adc[1], group))
        nh_fault(p, "ADC2 has a trigger of its own while ADC1 starts it (RM 18.5)");
    adc_start(p, c, 1, group);
    adc_irqs(p, c, 1);
}

/* -------------------------------------------------------------- registers */

static void adc_shows(nh_part *p, chip *c, int n, int rank) {
    (void)p;
    c->adc[n].each[rank] = (uint16_t)c->adc[n].dr;
}

enum { ADC_SPT3 = 0x50, ADC_OVSP = 0x80 };

/* DMA for both together is refused, so each asks for itself. */
static bool adc_loses(chip *c, int n) {
    (void)c, (void)n;
    return false;
}
static void adc_requests(nh_part *p, chip *c, int n) {
    dma_ask(p, c, ADC_REQUEST(n), c->adc[n].asks);
}
static void adc_all_moved(chip *c, int request) {
    (void)c, (void)request;
}

static uint32_t *adc_register_more(adc *a, uint32_t reg, uint32_t *mask) {
    if (reg == ADC_SPT3) {
        *mask = 0x1fffff;
        return &a->smpr3;
    }
    if (reg != ADC_OVSP)
        return NULL;
    *mask = 0x7ff;
    return &a->ovsp;
}

/* RM 18.6.3. A bit that starts something is the program's last word on it, so it comes before the starts. */
static void write_cr2_more(nh_part *p, chip *c, int n, uint32_t old, uint32_t value) {
    adc *a = &c->adc[n];
    if (value & (ADCAL | ADCALINIT)) {
        if (!(old & ADON) || c->now < a->steady)
            nh_fault(p, "ADC%d is calibrated before RDY in ADC_STS is set (RM 18.4.2.1)", n + 1);
        if (adc_bits(a) != 12)
            nh_fault(p, "ADC%d is calibrated with less than 12 bits (RM 18.4.2.1)", n + 1);
        a->calibrates = c->now + (nh_time)CALIBRATES * adc_cycles(c) * c->rcc.hclk / 1000;
    }
    if (value & ADABRT) { /* RM 18.4.4: the sequences return to their first channels. */
        if (c->adc_ccr & 31)
            nh_fault(p, "ADABRT of ADC%d is set while both converters work together (RM 18.5)", n + 1);
        a->left[REGULAR] = a->left[INJECTED] = a->rank[REGULAR] = a->rank[INJECTED] = 0;
        a->sum[REGULAR] = a->sum[INJECTED] = a->taken[REGULAR] = a->taken[INJECTED] = 0;
        adc_next(p, c, n, false);
    }
    if (a->ovsp & OOSTREN && a->ovsp & OOSEN)
        refuse(p, "a trigger for each sample of the oversampling (OOSTREN in ADC_OVSP)");
    /* RM 18.6.3, ADCEN: "When this bit in ON state, write another ON command can start a regular group conversion."
     * That nothing else may change for it is what ST says of the same bit (RM0008 11.12.3). */
    if ((old & value & ADON) && value == old && !(value & (SWSTART | JSWSTART)))
        adc_start(p, c, n, REGULAR);
}

static uint32_t adc_shown(const chip *c, const adc *a, uint32_t reg, uint32_t word, uint64_t *until) {
    bool ready = (a->cr2 & ADON) && c->now >= a->steady;
    if (((a->cr2 & ADON) && !ready) || c->now < a->calibrates)
        *until = 0;
    if (reg == ADC_SR)
        return word | (ready ? RDY : 0);
    return reg == ADC_CR2 && c->now < a->calibrates ? word | ADCAL : word;
}

enum { ADC_CSTS = 0x00, ADC_CCTRL = 0x04, ADC_CODT = 0x08, ADC1_ODT1 = 0x10, ADC2_ODT16 = 0x8c };
#define MSDMASEL (3u << 14 | BIT(28))

static uint32_t adc_common_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u, value = 0;
    uint64_t until = NEVER;
    if (word == ADC_CSTS)
        value = adc_shown(c, &c->adc[0], ADC_SR, c->adc[0].sr, &until) |
                adc_shown(c, &c->adc[1], ADC_SR, c->adc[1].sr, &until) << 8;
    else if (word == ADC_CCTRL)
        value = c->adc_ccr;
    else if (word == ADC_CODT)
        value = c->adc[1].dr << 16 | c->adc[0].dr;
    else if (word >= ADC1_ODT1 && word <= ADC2_ODT16)
        value = c->adc[(word - ADC1_ODT1) >> 6].each[(word - ADC1_ODT1) >> 2 & 15];
    else
        no_register(p, "ADC", reg + 0x300);
    if (until)
        stays(p, c, until);
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void adc_common_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    if (word != ADC_CCTRL) {
        if (word > ADC2_ODT16)
            no_register(p, "ADC", reg + 0x300);
        return;
    }
    value = merged(c->adc_ccr, value, reg & 3, bytes);
    uint32_t mode = value & 31;
    if (mode && mode != 1 && mode != 5 && mode != 6)
        refuse(p, "converters that take turns (MSSEL in ADC_CCTRL)");
    if (value & MSDMASEL)
        refuse(p, "DMA for both converters together (MSDMASEL in ADC_CCTRL)");
    c->adc_ccr = value & 0x008f2f1f;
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
