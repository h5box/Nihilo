/* adc.c - the 12-bit converters (RM chapter 21), each for itself: the dual modes are not modelled.
 *
 * A converter counts halves of its clock from the start of the first conversion of a row, so that
 * nothing is lost by rounding to cycles of HCLK. The voltage is taken at the end of the sampling
 * time, as if the source had charged the capacitor completely by then. */

enum {
    ADC_ISR = 0x00,
    ADC_IER = 0x04,
    ADC_CR = 0x08,
    ADC_CFGR = 0x0c,
    ADC_CFGR2 = 0x10,
    ADC_SMPR1 = 0x14,
    ADC_SMPR2 = 0x18,
    ADC_TR1 = 0x20,
    ADC_TR3 = 0x28,
    ADC_SQR1 = 0x30,
    ADC_SQR4 = 0x3c,
    ADC_DR = 0x40,
    ADC_JSQR = 0x4c,
    ADC_OFR1 = 0x60,
    ADC_OFR4 = 0x6c,
    ADC_JDR1 = 0x80,
    ADC_JDR4 = 0x8c,
    ADC_AWD2CR = 0xa0,
    ADC_AWD3CR = 0xa4,
    ADC_DIFSEL = 0xb0,
    ADC_CALFACT = 0xb4,
    ADC_GCOMP = 0xc0,
};
/* ISR and IER */
#define ADRDY BIT(0)
#define EOSMP BIT(1)
#define EOC BIT(2)
#define EOS BIT(3)
#define OVR BIT(4)
#define JEOC BIT(5)
#define JEOS BIT(6)
#define AWD(n) BIT(7 + (n))
#define JQOVF BIT(10)
/* CR */
#define ADEN BIT(0)
#define ADDIS BIT(1)
#define ADSTART BIT(2)
#define JADSTART BIT(3)
#define ADSTP BIT(4)
#define JADSTP BIT(5)
#define ADVREGEN BIT(28)
#define DEEPPWD BIT(29)
#define ADCALDIF BIT(30)
#define ADCAL BIT(31)
/* CFGR */
#define DMAEN BIT(0)
#define DMACFG BIT(1)
#define OVRMOD BIT(12)
#define CONT BIT(13)
#define AUTDLY BIT(14)
#define ALIGN BIT(15)
#define DISCEN BIT(16)
#define JDISCEN BIT(20)
#define JQM BIT(21)
#define AWD1SGL BIT(22)
#define AWD1EN BIT(23)
#define JAWD1EN BIT(24)
#define JAUTO BIT(25)
#define JQDIS BIT(31)
/* CFGR2 */
#define ROVSE BIT(0)
#define JOVSE BIT(1)
#define TROVS BIT(9)
#define ROVSM BIT(10)
#define GCOMP BIT(16)
/* OFR */
#define SATEN BIT(25)
#define OFFSETPOS BIT(24)
#define OFFSET_EN BIT(31)
/* The common CCR */
#define VREFEN BIT(22)
#define VSENSESEL BIT(23)
#define VBATSEL BIT(24)

#define CDMACFG BIT(13)
/* What the slave of two converters that work together has from its master */
#define SHARED (CONT | AUTDLY | DISCEN | 7u << 17 | JDISCEN | JQM | JAUTO)

/* Small packages have no pin for the reference, there it is the analog supply. */
#ifdef PIN_VREF
#define ADC_REFERENCE PIN_VREF
#else
#define ADC_REFERENCE PIN_VDDA
#endif

/* `doing`; the first two are the groups. */
enum { REGULAR, INJECTED, CALIBRATES, STARTS_UP, RESTS };
/* In halves of a clock. DS table 60: tCAL; tSTAB of one conversion; tLATR and tLATRINJ, of which the
 * asynchronous clock may add or take another half. */
enum { CALIBRATION = 2 * 116, POWER_UP = 2 * 15, LATENCY = 2 * 2, LATENCY_ABORT = 2 * 3 };
#define REGULATOR (20 * NH_US) /* DS table 60, tADCVREG_STUP */
/* What a calibration finds: not published, so an assumption. A converter that has another factor is
 * wrong by the difference in steps, which is an assumption as well. */
enum { FACTOR = 0x40 };

typedef struct adc_trigger {
    uint8_t timer; /* block + 1 */
    uint8_t what;  /* TELLS_... */
} adc_trigger;
#define TELLS_BY(timer, what)                                                                                          \
    { B_##timer + 1, what }
enum { ADC_LINES = 32 };
/* Tables 166 and 167 are about ADC1 and ADC2, tables 168 and 169 about the others: timers that this chip
 * has. Lines of EXTI stand below. */
static const adc_trigger adc_triggers[][2][ADC_LINES] = {
    {
        {
            [0] = TELLS_BY(TIM1, 0),
            [1] = TELLS_BY(TIM1, 1),
            [2] = TELLS_BY(TIM1, 2),
            [3] = TELLS_BY(TIM2, 1),
            [4] = TELLS_BY(TIM3, TELLS_TRGO),
            [5] = TELLS_BY(TIM4, 3),
            [7] = TELLS_BY(TIM8, TELLS_TRGO),
            [8] = TELLS_BY(TIM8, TELLS_TRGO2),
            [9] = TELLS_BY(TIM1, TELLS_TRGO),
            [10] = TELLS_BY(TIM1, TELLS_TRGO2),
            [11] = TELLS_BY(TIM2, TELLS_TRGO),
            [12] = TELLS_BY(TIM4, TELLS_TRGO),
            [13] = TELLS_BY(TIM6, TELLS_TRGO),
            [14] = TELLS_BY(TIM15, TELLS_TRGO),
            [15] = TELLS_BY(TIM3, 3),
            [30] = TELLS_BY(TIM7, TELLS_TRGO),
#ifdef CHIP_IS_BIG
            [16] = TELLS_BY(TIM20, TELLS_TRGO),
            [17] = TELLS_BY(TIM20, TELLS_TRGO2),
            [18] = TELLS_BY(TIM20, 0),
            [19] = TELLS_BY(TIM20, 1),
            [20] = TELLS_BY(TIM20, 2),
#endif
        },
        {
            [0] = TELLS_BY(TIM1, TELLS_TRGO),
            [1] = TELLS_BY(TIM1, 3),
            [2] = TELLS_BY(TIM2, TELLS_TRGO),
            [3] = TELLS_BY(TIM2, 0),
            [4] = TELLS_BY(TIM3, 3),
            [5] = TELLS_BY(TIM4, TELLS_TRGO),
            [7] = TELLS_BY(TIM8, 3),
            [8] = TELLS_BY(TIM1, TELLS_TRGO2),
            [9] = TELLS_BY(TIM8, TELLS_TRGO),
            [10] = TELLS_BY(TIM8, TELLS_TRGO2),
            [11] = TELLS_BY(TIM3, 2),
            [12] = TELLS_BY(TIM3, TELLS_TRGO),
            [13] = TELLS_BY(TIM3, 0),
            [14] = TELLS_BY(TIM6, TELLS_TRGO),
            [15] = TELLS_BY(TIM15, TELLS_TRGO),
            [27] = TELLS_BY(TIM16, 0),
            [30] = TELLS_BY(TIM7, TELLS_TRGO),
#ifdef CHIP_IS_BIG
            [16] = TELLS_BY(TIM20, TELLS_TRGO),
            [17] = TELLS_BY(TIM20, TELLS_TRGO2),
            [18] = TELLS_BY(TIM20, 3),
#endif
        },
    },
#ifdef CHIP_IS_BIG
    {
        {
            [0] = TELLS_BY(TIM3, 0),
            [1] = TELLS_BY(TIM2, 2),
            [2] = TELLS_BY(TIM1, 2),
            [3] = TELLS_BY(TIM8, 0),
            [4] = TELLS_BY(TIM3, TELLS_TRGO),
            [6] = TELLS_BY(TIM4, 0),
            [7] = TELLS_BY(TIM8, TELLS_TRGO),
            [8] = TELLS_BY(TIM8, TELLS_TRGO2),
            [9] = TELLS_BY(TIM1, TELLS_TRGO),
            [10] = TELLS_BY(TIM1, TELLS_TRGO2),
            [11] = TELLS_BY(TIM2, TELLS_TRGO),
            [12] = TELLS_BY(TIM4, TELLS_TRGO),
            [13] = TELLS_BY(TIM6, TELLS_TRGO),
            [14] = TELLS_BY(TIM15, TELLS_TRGO),
            [15] = TELLS_BY(TIM2, 0),
            [16] = TELLS_BY(TIM20, TELLS_TRGO),
            [17] = TELLS_BY(TIM20, TELLS_TRGO2),
            [18] = TELLS_BY(TIM20, 0),
            [30] = TELLS_BY(TIM7, TELLS_TRGO),
        },
        {
            [0] = TELLS_BY(TIM1, TELLS_TRGO),
            [1] = TELLS_BY(TIM1, 3),
            [2] = TELLS_BY(TIM2, TELLS_TRGO),
            [3] = TELLS_BY(TIM8, 1),
            [4] = TELLS_BY(TIM4, 2),
            [5] = TELLS_BY(TIM4, TELLS_TRGO),
            [6] = TELLS_BY(TIM4, 3),
            [7] = TELLS_BY(TIM8, 3),
            [8] = TELLS_BY(TIM1, TELLS_TRGO2),
            [9] = TELLS_BY(TIM8, TELLS_TRGO),
            [10] = TELLS_BY(TIM8, TELLS_TRGO2),
            [11] = TELLS_BY(TIM1, 2),
            [12] = TELLS_BY(TIM3, TELLS_TRGO),
            [14] = TELLS_BY(TIM6, TELLS_TRGO),
            [15] = TELLS_BY(TIM15, TELLS_TRGO),
            [16] = TELLS_BY(TIM20, TELLS_TRGO),
            [17] = TELLS_BY(TIM20, TELLS_TRGO2),
            [18] = TELLS_BY(TIM20, 1),
            [30] = TELLS_BY(TIM7, TELLS_TRGO),
        },
    },
#endif
};
/* The triggers that are lines of EXTI, for both groups, and which lines */
static const struct {
    uint8_t trigger, line;
} adc_lines[2][2] = {{{6, 11}, {6, 15}}, {{5, 2}, {13, 3}}};
/* ADC1 and ADC2 have a clock and triggers in common, and so do the others. */
static int family(int n) {
    return n >= 2;
}

/* 21.4.30: ADC1 leads ADC2 and ADC3 leads ADC4, ADC5 is alone. The one that starts a group of this one: */
static int leader(const chip *c, int n, int group) {
    uint32_t dual = n < 4 ? c->adc_ccr[n / 2] & 31 : 0;
    return dual == 1 || dual == (group == REGULAR ? 6 : 5) ? n & ~1 : n;
}

static bool together(const chip *c, int n, int group) {
    return n < 4 && leader(c, n & ~1, group) == leader(c, n | 1, group);
}

/* MDMA: one request for the data of both. 10b or 11b, else 0 */
static uint32_t joint_dma(const chip *c, int n) {
    return together(c, n, REGULAR) ? c->adc_ccr[n / 2] >> 14 & 3 : 0;
}

static const uint8_t adc_pads[ADCS][19] = {ADC_PADS}; /* pad + 1 of each channel */

/* ------------------------------------------------------------------ clock */

/* Half a clock of the converters in femtoseconds: 21.4.3, and 21.8.2 for the dividers */
static uint64_t adc_half(const chip *c, int n) {
    static const uint16_t dividers[16] = {1, 2, 4, 6, 8, 10, 12, 16, 32, 64, 128, 256};
    uint32_t ccr = c->adc_ccr[family(n)], mode = ccr >> 16 & 3;
    if (mode)
        return (c->rcc.hclk << (mode - 1)) / 2;
    return kernel_fs(c, B_ADC1 + n) * dividers[ccr >> 18 & 15] / 2;
}

static const char *const common_names[2] = {"ADC12", "ADC345"};

/* DS table 60, fADC for single-ended inputs */
static void check_adc_clock(nh_part *p, chip *c, int which) {
    uint64_t half = adc_half(c, which);
    int on = 0;
    for (int n = 0; n < ADCS; n++)
        on += c->adc[n].cr & ADEN;
    if (!half) {
        const char *name = common_names[family(which)];
        nh_fault(p, "the ADC has no clock: neither CKMODE in %s_CCR nor %sSEL in RCC_CCIPR selects one that runs", name,
                 name);
        return;
    }
    double mhz = 0.5e9 / (double)half, most = c->pwr.range2 ? 26 : on < 2 ? 60 : nh_volts(p, PIN_VDDA) >= 2.7 ? 52 : 42;
    if (mhz > 1.001 * most || mhz < 0.139)
        nh_fault(p, "the ADC runs at %.2f MHz, but 0.14 to %.0f MHz are allowed here (DS table %d)", mhz, most,
                 DS_TABLE(60));
}

/* Rings when so many halves of a clock have gone by since `begun`. */
static void adc_wait(chip *c, int n, uint32_t halves) {
    adc *a = &c->adc[n];
    a->halves += halves;
    uint64_t span = a->halves * adc_half(c, n), cycle = c->rcc.hclk;
    wait_cycle(c, WAIT_ADC1 + n, span && cycle ? a->begun + (span + cycle - 1) / cycle : NEVER);
}

static void adc_irqs(nh_part *p, chip *c, int n) {
    irq_share(p, c, adc_irq(n), n, c->adc[n].isr & c->adc[n].ier);
    dma_ask(p, c, adc_request(n), c->adc[n].asks);
}

/* ----------------------------------------------------------------- groups */

static int group_length(const adc *a, int group) {
    return (int)(group == REGULAR ? a->sqr[0] & 15 : a->jsqr & 3) + 1;
}

static int channel_of(const adc *a, int group, int rank) {
    if (group == INJECTED)
        return a->jsqr >> (rank == 3 ? 27 : 9 + 6 * rank) & 31;
    return a->sqr[(rank + 1) / 5] >> 6 * ((rank + 1) % 5) & 31;
}

/* 21.7.6, in halves of a clock */
static uint32_t sampling_halves(const adc *a, int channel) {
    static const uint16_t halves[] = {5, 13, 25, 49, 95, 185, 495, 1281};
    uint32_t code = a->smpr[channel / 10] >> 3 * (channel % 10) & 7;
    return halves[code] + (!code && (a->smpr[0] & BIT(31)) ? 2 : 0);
}

/* Figures 84 to 88: what the channels without a pad lead to */
enum { NOWHERE, SENSOR, BATTERY, REFERENCE, AMPLIFIER_1 };
static double opamp_volts(nh_part *p, chip *c, int i);
static const uint8_t adc_inside[ADCS][19] = {
    {[13] = AMPLIFIER_1, [16] = SENSOR, [17] = BATTERY, [18] = REFERENCE},
    {[16] = AMPLIFIER_1 + 1, [18] = AMPLIFIER_1 + 2},
#ifdef CHIP_IS_BIG
    {[13] = AMPLIFIER_1 + 2, [17] = BATTERY, [18] = REFERENCE},
    {[17] = AMPLIFIER_1 + 5, [18] = REFERENCE},
    {[3] = AMPLIFIER_1 + 4, [4] = SENSOR, [5] = AMPLIFIER_1 + 3, [17] = BATTERY, [18] = REFERENCE},
#endif
};

/* A voltage that is so much more than the highest a converter tells is no rounding of a divider. */
#define ABOVE_RANGE 1.02

static double single_volts(nh_part *p, chip *c, int n, int channel) {
    int pad = channel < 19 ? adc_pads[n][channel] - 1 : -1;
    if (pad >= 0 && bonded(c, pad)) {
        if (pad_mode(c, pad) != MODE_ANALOG)
            nh_fault(p, PAD_FORMAT " is converted, but it is not in analog mode (RM 9.3.12)", PAD_NAME(pad));
        double volts = nh_volts(p, c->pin_of[pad]), most = nh_volts(p, ADC_REFERENCE);
        if (volts > ABOVE_RANGE * most)
            nh_note_once(p, PAD_FORMAT " has %.2f V, but its converter reads %.2f V at most", PAD_NAME(pad), volts,
                         most);
        return volts;
    }
    uint32_t on = c->adc_ccr[family(n)];
    int inside = pad < 0 && channel < 19 ? adc_inside[n][channel] : NOWHERE;
    if (inside == SENSOR && (on & VSENSESEL)) /* DS table 81; the die is as warm as the air. */
        return 0.76 + 0.0025 * (nh_ambient(p) - 30);
    if (inside == BATTERY && (on & VBATSEL))
        return nh_volts(p, PIN_VBAT) / 3;
    if (inside == REFERENCE && (on & VREFEN))
        return nh_stimulus(p, STIM_REFERENCE);
    if (inside >= AMPLIFIER_1)
        return opamp_volts(p, c, inside - AMPLIFIER_1);
    nh_fault(p, "ADC%d converts channel %d, which leads nowhere on this chip as it is set up", n + 1, channel);
    return 0;
}

/* 21.4.7: from 0 to 1 of the range */
static double adc_ratio(nh_part *p, chip *c, int n, int channel) {
    double reference = nh_volts(p, ADC_REFERENCE), volts = single_volts(p, c, n, channel);
    if (c->adc[n].difsel >> channel & 1)
        return 0.5 + (volts - single_volts(p, c, n, channel + 1)) / reference / 2;
    return volts / reference;
}

/* About a normal distribution, with a deviation of 1. The same sample of the same chip since it came on always has the
 * same noise, so that two runs of which one begins a microsecond later can be compared. */
static double adc_noise(uint64_t which, uint64_t sample, int n) {
    uint64_t x = which + sample * ADCS + (uint64_t)n + 0x9e3779b97f4a7c15u; /* splitmix64 */
    x = (x ^ x >> 30) * 0xbf58476d1ce4e5b9u;
    x = (x ^ x >> 27) * 0x94d049bb133111ebu;
    x ^= x >> 31;
    double sum = 0;
    for (int i = 0; i < 4; i++)
        sum += ((double)(x >> 16 * i & 0xffff) + 0.5) / 65536 - 0.5;
    return sum * 1.7320508075688772; /* four of a variance of 1/12 each */
}

/* The input is taken now. */
static void take_sample(nh_part *p, chip *c, int n, int channel) {
    adc *a = &c->adc[n];
    int factor = (int)(a->difsel >> channel & 1 ? a->calfact >> 16 : a->calfact) & 0x7f;
    double ratio = adc_ratio(p, c, n, channel);
    /* How far two converters of a piece agree is not published: neighbours err to opposite sides. */
    double off = nh_stimulus(p, STIM_ADC_OFFSET) + nh_stimulus(p, STIM_ADC_GAIN) * ratio;
    double code = ratio * 4096 + 0.5 + FACTOR - (a->calibrated ? factor : 0) + (n & 1 ? -off : off) +
                  nh_stimulus(p, STIM_ADC_NOISE) * adc_noise(nh_which(p), a->samples++, n);
    /* 21.4.22: fewer bits are the upper ones. */
    uint32_t left_out = 2 * (a->cfgr >> 3 & 3);
    uint32_t whole = code <= 0 || !(code == code) ? 0 : code >= 4095 ? 4095 : (uint32_t)code;
    int pad = channel < 19 ? adc_pads[n][channel] - 1 : -1;
    a->code = nh_converted(p, pad >= 0 && bonded(c, pad) ? c->pin_of[pad] : ADC_REFERENCE, whole >> left_out,
                           4095u >> left_out)
              << left_out;
}

/* DS table 61: the shortest sampling time does not do for the slow channels. */
static void check_sampling(nh_part *p, chip *c, int n, int channel) {
    uint32_t halves = sampling_halves(&c->adc[n], channel);
    double ns = (double)(halves * adc_half(c, n)) / 1e6;
    if ((channel < 1 || channel > 5) && halves < 13 && ns < 108)
        nh_fault(p, "channel %d of ADC%d is a slow one and needs 6.5 clocks of sampling, not %.1f ns (DS table %d)",
                 channel, n + 1, ns, DS_TABLE(61));
    if (channel < 19 && adc_inside[n][channel] >= AMPLIFIER_1 && ns < 200)
        nh_fault(p, "an operational amplifier needs 200 ns of sampling, not %.1f ns (DS table %d)", ns, DS_TABLE(74));
}

/* 21.4.29 */
static bool oversampled(const adc *a, int group) {
    return a->cfgr2 & (group == REGULAR ? ROVSE : JOVSE);
}

static void convert(nh_part *p, chip *c, int n, int group, uint32_t latency) {
    adc *a = &c->adc[n];
    int channel = channel_of(a, group, a->rank[group]);
    if (latency) {
        a->begun = c->cycle;
        a->halves = 0;
        check_adc_clock(p, c, n);
    }
    check_sampling(p, c, n, channel);
    if (together(c, n, group)) {
        const adc *other = &c->adc[n ^ 1];
        if (other->doing == group && !other->sampled && channel < 19 && adc_pads[n][channel] &&
            adc_pads[n][channel] == adc_pads[n ^ 1][channel_of(other, group, other->rank[group]) % 19])
            nh_fault(p, "ADC%d and ADC%d sample the same pin at the same time (RM 21.4.30)", (n & ~1) + 1, (n | 1) + 1);
    }
    a->doing = (uint8_t)group;
    a->sampled = false;
    adc_wait(c, n, latency + sampling_halves(a, channel));
}

/* 21.4.30: regular conversions made together stop together for an injected one of either converter. */
static bool held(const chip *c, int n) {
    return together(c, n, REGULAR) && c->adc[n ^ 1].left[INJECTED];
}

/* Takes up what has been left over: injected conversions go first. */
static void adc_next(nh_part *p, chip *c, int n, uint32_t latency) {
    adc *a = &c->adc[n];
    if (a->left[INJECTED]) {
        convert(p, c, n, INJECTED, latency);
        return;
    }
    uint64_t begun = a->begun, halves = a->halves;
    if (a->left[REGULAR] && !held(c, n))
        convert(p, c, n, REGULAR, latency);
    else
        a->doing = RESTS;
    if (!together(c, n, REGULAR))
        return;
    adc *other = &c->adc[n ^ 1];
    if (other->doing != RESTS || !other->left[REGULAR] || other->left[INJECTED])
        return;
    other->begun = begun;
    other->halves = halves;
    convert(p, c, n ^ 1, REGULAR, latency);
}

/* Starts a group, or in discontinuous mode its next part (21.4.20). 21.4.18: while a group is under way
 * its triggers do nothing. */
static void adc_start(nh_part *p, chip *c, int n, int group) {
    adc *a = &c->adc[n];
    if (a->left[group] || (group == REGULAR && a->frozen))
        return;
    /* Tables 175 and 176: one sum for both groups, and an injected one leaves it alone only in the continued mode. */
    if (group == INJECTED && (oversampled(a, INJECTED) || (a->cfgr2 & (ROVSM | TROVS))))
        a->sum = a->taken = 0;
    int left = group_length(a, group) - a->rank[group];
    if (group == REGULAR && oversampled(a, REGULAR) && (a->cfgr2 & TROVS)) {
        left = 1;
    } else if (a->cfgr & (group == REGULAR ? DISCEN : JDISCEN)) {
        int part = group == REGULAR ? (int)(a->cfgr >> 17 & 7) + 1 : 1;
        left = left < part ? left : part;
    }
    a->left[group] = (uint8_t)left;
    if (group == INJECTED && together(c, n, REGULAR) && !together(c, n, INJECTED) && c->adc[n ^ 1].doing == REGULAR) {
        c->adc[n ^ 1].doing = RESTS;
        wait_cycle(c, WAIT_ADC1 + (n ^ 1), NEVER);
    }
    if (a->doing == RESTS && !(group == REGULAR && held(c, n)))
        convert(p, c, n, group, LATENCY);
    else if (group == INJECTED && a->doing == REGULAR)
        convert(p, c, n, INJECTED, LATENCY_ABORT); /* 21.4.19: the regular one is done again later. */
}

/* A trigger or software starts a group, and with it that of the slave. */
static void adc_begin(nh_part *p, chip *c, int n, int group) {
    adc_start(p, c, n, group);
    if (together(c, n, group))
        adc_start(p, c, n | 1, group);
}

static uint32_t trigger_polarity(const chip *c, int n, int group) {
    const adc *a = &c->adc[leader(c, n, group)];
    return group == REGULAR ? a->cfgr >> 10 & 3 : a->jsqr >> 7 & 3;
}

static bool queue_on(const adc *a) {
    return !(a->cfgr & JQDIS);
}

/* Whether a group waits for its trigger, or would hear it while it is under way */
static bool awaits(const chip *c, int n, int group) {
    const adc *a = &c->adc[n];
    if (!(a->cr & (group == REGULAR ? ADSTART : JADSTART)) || !trigger_polarity(c, n, group) ||
        leader(c, n, group) != n)
        return false;
    return group == REGULAR || !queue_on(a) || !(a->cfgr & JQM) || a->contexts;
}

static uint32_t trigger_selected(const adc *a, int group) {
    return group == REGULAR ? a->cfgr >> 5 & 31 : a->jsqr >> 2 & 31;
}

static void adc_hears(nh_part *p, chip *c, int timer, int what, uint32_t edges) {
    for (int n = 0; n < ADCS; n++) {
        const adc *a = &c->adc[n];
        for (int group = INJECTED; group >= REGULAR; group--) {
            if (!awaits(c, n, group))
                continue;
            adc_trigger from = adc_triggers[family(n)][group][trigger_selected(a, group)];
            if (from.timer == traits[timer].block + 1 && from.what == what && (edges & trigger_polarity(c, n, group)))
                adc_begin(p, c, n, group);
        }
    }
}

/* What a timer tells that starts conversions */
static uint32_t adc_listens(const chip *c, int timer) {
    uint32_t what = 0;
    for (int n = 0; n < ADCS; n++)
        for (int group = REGULAR; group <= INJECTED; group++) {
            adc_trigger from = adc_triggers[family(n)][group][trigger_selected(&c->adc[n], group)];
            if (awaits(c, n, group) && from.timer == traits[timer].block + 1)
                what |= BIT(from.what);
        }
    return what;
}

/* A line of EXTI has seen its edge: a pulse, so that the polarity does not matter. */
static void adc_line(nh_part *p, chip *c, int line) {
    for (int n = 0; n < ADCS; n++)
        for (int group = INJECTED; group >= REGULAR; group--)
            if (adc_lines[family(n)][group].line == line && awaits(c, n, group) &&
                trigger_selected(&c->adc[n], group) == adc_lines[family(n)][group].trigger)
                adc_begin(p, c, n, group);
}

/* Input 29 of both groups of all converters is the output of LPTIM1, tables 166 to 169. */
static void adc_hears_lptim(nh_part *p, chip *c, uint32_t edge) {
    for (int n = 0; n < ADCS; n++)
        for (int group = INJECTED; group >= REGULAR; group--)
            if (awaits(c, n, group) && trigger_selected(&c->adc[n], group) == 29 &&
                (edge & trigger_polarity(c, n, group)))
                adc_begin(p, c, n, group);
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

static void adc_stop(nh_part *p, chip *c, int n, int group) {
    adc *a = &c->adc[n];
    a->left[group] = a->rank[group] = 0;
    if (group == INJECTED || !oversampled(a, INJECTED) || a->doing != INJECTED)
        a->sum = a->taken = 0;
    if (a->doing != group)
        return;
    wait_cycle(c, WAIT_ADC1 + n, NEVER);
    adc_next(p, c, n, LATENCY);
}

/* ---------------------------------------------------------------- results */

/* 21.4.26 */
static uint32_t adc_result(adc *a, int channel) {
    int drop = 2 * (int)(a->cfgr >> 3 & 3), bits = 12 - drop;
    int32_t value = (int32_t)a->code >> drop, most = (int32_t)BIT(bits) - 1;
    if (a->cfgr2 & GCOMP)
        value = (value * (int32_t)a->gcomp + 2048) >> 12;
    bool offset = false, positive = false;
    for (int i = 0; i < 4 && !offset; i++) {
        uint32_t r = a->ofr[i];
        if (!(r & OFFSET_EN) || (int)(r >> 26 & 31) != channel)
            continue;
        int32_t by = (int32_t)(r & 0xfff) >> drop;
        value += r & OFFSETPOS ? by : -by;
        positive = r & SATEN;
        if (positive)
            value = value < 0 ? 0 : value > most ? most : value;
        offset = true;
    }
    a->seen = value < 0 ? 0 : (uint32_t)value << drop;
    if (a->cfgr & ALIGN) /* figures 117 and 118 */
        value *= bits == 6 ? (offset ? 2 : 4) : 1 << (offset && !positive ? 15 - bits : 16 - bits);
    return (uint32_t)value & 0xffff;
}

/* 21.4.29: adds up one conversion more. False until there are enough of them; then *result is what the data
 * register gets, and the watchdogs see its upper 12 bits. */
static bool oversample(adc *a, uint32_t *result) {
    uint32_t shift = a->cfgr2 >> 5 & 15;
    a->sum += a->code >> 2 * (a->cfgr >> 3 & 3);
    if (++a->taken < 2u << (a->cfgr2 >> 2 & 7))
        return false;
    *result = (a->sum + (shift ? BIT(shift - 1) : 0)) >> shift & 0xffff;
    a->seen = *result >> 4;
    a->sum = a->taken = 0;
    return true;
}

/* 21.4.28 */
static void watch_levels(adc *a, int group, int channel) {
    bool first = (a->cfgr & (group == REGULAR ? AWD1EN : JAWD1EN)) &&
                 (!(a->cfgr & AWD1SGL) || (int)(a->cfgr >> 26 & 31) == channel);
    bool guarded[3] = {first, a->awdcr[0] >> channel & 1, a->awdcr[1] >> channel & 1};
    for (int i = 0; i < 3; i++) {
        if (!guarded[i])
            continue;
        uint32_t value = i ? a->seen >> 4 : a->seen, field = i ? 0xff : 0xfff;
        if (value >= (a->tr[i] & field) && value <= (a->tr[i] >> 16 & field)) {
            if (!i)
                a->outside = 0;
            continue;
        }
        if (i || ++a->outside > (a->tr[0] >> 12 & 7)) {
            a->isr |= AWD(i);
            if (!i)
                a->outside = 0;
        }
    }
}

/* 21.4.21: the context has been used, the next one takes its place. */
static void context_used(adc *a) {
    if (!queue_on(a))
        return;
    if (a->contexts == 2)
        a->jsqr = a->next_jsqr;
    else if (a->cfgr & JQM)
        a->jsqr = 0;
    a->contexts = a->contexts == 2;
}

static void group_over(nh_part *p, chip *c, int n, int group) {
    adc *a = &c->adc[n];
    a->rank[group] = 0;
    a->isr |= group == REGULAR ? EOS : JEOS;
    if (group == INJECTED) {
        if (!trigger_polarity(c, n, group) && !queue_on(a))
            a->cr &= ~JADSTART;
        context_used(a);
        adc_listens_anew(p, c);
        return;
    }
    if (a->cfgr & JAUTO)
        a->left[INJECTED] = (uint8_t)group_length(a, INJECTED);
    if ((a->cfgr & CONT) && !(a->cfgr & DISCEN) && !a->frozen)
        a->left[REGULAR] = (uint8_t)group_length(a, REGULAR);
}

static void conversion_over(nh_part *p, chip *c, int n) {
    adc *a = &c->adc[n];
    int group = a->doing, rank = a->rank[group], channel = channel_of(a, group, rank);
    uint32_t result;
    if (!oversampled(a, group)) {
        result = adc_result(a, channel);
    } else if (!oversample(a, &result)) {
        if (group == REGULAR && (a->cfgr2 & TROVS)) { /* the next one comes with the next trigger */
            a->left[REGULAR] = 0;
            if (!trigger_polarity(c, n, REGULAR))
                a->cr &= ~ADSTART;
        }
        adc_next(p, c, n, 0);
        return;
    }
    a->rank[group]++;
    a->left[group]--;
    watch_levels(a, group, channel);
    if (group == INJECTED) {
        a->jdr[rank] = (uint16_t)result;
        a->isr |= JEOC;
    } else {
        /* 21.4.26, "ADC overrun" */
        if (a->isr & EOC)
            a->isr |= OVR;
        if (!(a->isr & OVR) || (a->cfgr & OVRMOD))
            a->dr = (uint16_t)result;
        a->isr |= EOC;
        /* 21.4.30, "Overrun detection" */
        uint32_t other = n < 4 && (c->adc_ccr[n / 2] & 31) ? c->adc[n ^ 1].isr : 0;
        bool whole = !((a->isr | other) & OVR);
        if (joint_dma(c, n)) {
            c->adc[n & ~1].asks = whole && (other & EOC);
            adc_irqs(p, c, n & ~1);
        } else {
            a->asks = (a->cfgr & DMAEN) && whole;
        }
    }
    if (a->rank[group] >= group_length(a, group))
        group_over(p, c, n, group);
    /* 21.4.15: in discontinuous mode the start is over with each part. */
    if (group == REGULAR && !a->left[REGULAR] && !trigger_polarity(c, n, REGULAR))
        a->cr &= ~ADSTART;
    adc_next(p, c, n, 0);
}

/* 21.4.26, "DMA one shot mode": the last transfer has been made. */
static void adc_moved(nh_part *p, chip *c, int request) {
    for (int n = 0; n < ADCS; n++) {
        adc *a = &c->adc[n];
        bool joint = joint_dma(c, n);
        if (request != adc_request(joint ? n & ~1 : n))
            continue;
        if (joint ? c->adc_ccr[n / 2] & CDMACFG : (a->cfgr & DMACFG) || !(a->cfgr & DMAEN))
            continue;
        a->frozen = true;
        adc_stop(p, c, n, REGULAR);
    }
}

static void adc_due(nh_part *p, chip *c, int n) {
    adc *a = &c->adc[n];
    if (a->doing == CALIBRATES) {
        a->cr &= ~ADCAL;
        a->calfact = a->cr & ADCALDIF ? (a->calfact & 0x7f) | FACTOR << 16 : (a->calfact & 0x7f0000) | FACTOR;
        a->calibrated = true;
        a->doing = RESTS;
        a->calibrated_at = c->cycle;
    } else if (a->doing == STARTS_UP) {
        a->isr |= ADRDY;
        a->doing = RESTS;
    } else if (a->doing != RESTS && !a->sampled) {
        static const uint8_t halves[] = {25, 21, 17, 13}; /* table 170 */
        a->sampled = true;
        take_sample(p, c, n, channel_of(a, a->doing, a->rank[a->doing]));
        if (a->doing == REGULAR)
            a->isr |= EOSMP;
        adc_wait(c, n, halves[a->cfgr >> 3 & 3]);
    } else if (a->doing != RESTS) {
        conversion_over(p, c, n);
    }
    adc_irqs(p, c, n);
}

/* -------------------------------------------------------------- registers */

static void adc_reset(nh_part *p, chip *c, int n) {
    c->adc[n] = (adc){.cr = DEEPPWD, .cfgr = JQDIS, .tr = {0x0fff0000, 0x00ff0000, 0x00ff0000}, .doing = RESTS};
    wait_cycle(c, WAIT_ADC1 + n, NEVER);
    adc_irqs(p, c, n);
}

static void adc_clock(nh_part *p, chip *c, int n) {
    adc *a = &c->adc[n];
    uint64_t half = adc_half(c, n);
    if (a->doing != RESTS && a->half && a->half != half)
        nh_fault(p, "the clock of ADC%d changes while it is at work", n + 1);
    a->half = half;
}

static uint32_t *adc_register(adc *a, uint32_t reg) {
    if (reg >= ADC_SQR1 && reg <= ADC_SQR4)
        return &a->sqr[(reg - ADC_SQR1) / 4];
    if (reg >= ADC_TR1 && reg <= ADC_TR3)
        return &a->tr[(reg - ADC_TR1) / 4];
    if (reg >= ADC_OFR1 && reg <= ADC_OFR4)
        return &a->ofr[(reg - ADC_OFR1) / 4];
    switch (reg) {
    case ADC_ISR:
        return &a->isr;
    case ADC_IER:
        return &a->ier;
    case ADC_CR:
        return &a->cr;
    case ADC_CFGR:
        return &a->cfgr;
    case ADC_CFGR2:
        return &a->cfgr2;
    case ADC_SMPR1:
        return &a->smpr[0];
    case ADC_SMPR2:
        return &a->smpr[1];
    case ADC_DR:
        return &a->dr;
    case ADC_JSQR:
        return &a->jsqr;
    case ADC_AWD2CR:
        return &a->awdcr[0];
    case ADC_AWD3CR:
        return &a->awdcr[1];
    case ADC_DIFSEL:
        return &a->difsel;
    case ADC_CALFACT:
        return &a->calfact;
    case ADC_GCOMP:
        return &a->gcomp;
    }
    return reg >= ADC_JDR1 && reg <= ADC_JDR4 ? &a->jdr[(reg - ADC_JDR1) / 4] : NULL;
}

/* The data of a regular conversion has been taken. */
static void data_taken(nh_part *p, chip *c, int n) {
    c->adc[n].isr &= ~EOC;
    c->adc[joint_dma(c, n) ? n & ~1 : n].asks = false;
    adc_irqs(p, c, n);
    if (joint_dma(c, n))
        adc_irqs(p, c, n ^ 1);
}

static uint32_t adc_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    adc *a = &c->adc[n];
    uint32_t word = reg & ~3u;
    const uint32_t *from = adc_register(a, word);
    if (!from) {
        no_register(p, blocks[B_ADC1 + n].name, reg);
        return 0;
    }
    uint32_t flag = word == ADC_DR ? EOC : word >= ADC_JDR1 && word <= ADC_JDR4 ? JEOC : 0;
    if (!flag) {
        stays(p, c, NEVER);
    } else if (a->isr & flag & EOC) {
        data_taken(p, c, n);
    } else if (a->isr & flag) {
        a->isr &= ~flag;
        adc_irqs(p, c, n);
    }
    return *from >> 8 * (reg & 3) & lanes(bytes);
}

/* 21.4.10: "There is no hardware protection to prevent these forbidden write accesses" */
static void calm(nh_part *p, const adc *a, int n, uint32_t starts, const char *what) {
    if (a->cr & starts)
        nh_fault(p, "%s of ADC%d is written while %s is set (RM 21.4.10)", what, n + 1,
                 a->cr & starts & ADSTART ? "ADSTART" : "JADSTART");
}

static void write_adc_cr(nh_part *p, chip *c, int n, uint32_t value) {
    adc *a = &c->adc[n];
    uint32_t orders = value & ~a->cr & (ADEN | ADDIS | ADSTART | JADSTART | ADSTP | JADSTP | ADCAL), old = a->cr;
    uint32_t supplies = ADVREGEN | DEEPPWD | ADCALDIF;
    if ((value ^ old) & supplies) {
        if (old & ~supplies)
            nh_fault(p, "ADVREGEN, DEEPPWD or ADCALDIF changes while ADC%d is on (RM 21.7.3)", n + 1);
        a->cr = (old & ~supplies) | (value & supplies);
        if (value & DEEPPWD) {
            a->cr &= ~ADVREGEN; /* 21.4.6: and the calibration is lost. */
            a->calibrated = false;
        }
        if (a->cr & ~old & ADVREGEN)
            a->steady = c->now + REGULATOR;
    }
    bool supplied = (a->cr & ADVREGEN) && c->now >= a->steady;
    if ((orders & (ADCAL | ADEN)) && !supplied)
        nh_fault(p, "ADC%d is calibrated or enabled before its regulator has been on for 20 us (RM 21.4.6)", n + 1);
    if (orders & ADCAL) {
        if (old & ADEN)
            nh_fault(p, "ADC%d is calibrated while it is enabled (RM 21.4.8)", n + 1);
        a->cr |= ADCAL;
        a->doing = CALIBRATES;
        a->begun = c->cycle;
        a->halves = 0;
        check_adc_clock(p, c, n);
        adc_wait(c, n, CALIBRATION);
    }
    if (orders & ADEN) {
        /* 21.4.9: "ADEN bit cannot be set when ADCAL is set and during four ADC clock cycles after" */
        uint64_t since = (c->cycle - a->calibrated_at) * c->rcc.hclk;
        if ((old & ADCAL) || (a->calibrated_at && since < 8 * adc_half(c, n))) {
            nh_fault(p, "ADEN of ADC%d is set less than four clocks after its calibration and is lost (RM 21.4.9)",
                     n + 1);
        } else {
            a->cr |= ADEN;
            a->doing = STARTS_UP;
            a->begun = c->cycle;
            a->halves = 0;
            check_adc_clock(p, c, n);
            adc_wait(c, n, POWER_UP);
        }
    }
    /* 21.4.30: a slave has what its master is told. */
    for (int group = REGULAR; group <= INJECTED; group++) {
        uint32_t start = group == REGULAR ? ADSTART : JADSTART, stop = group == REGULAR ? ADSTP : JADSTP;
        if (!together(c, n, group))
            continue;
        if (n & 1) {
            if (orders & start)
                nh_fault(p, "ADC%d is started, but its master ADC%d starts both (RM 21.4.30)", n + 1, n);
            orders &= ~start;
            value &= ~stop;
        } else if (orders & start) {
            adc *slave = &c->adc[n + 1];
            if (slave->cr & ADEN && slave->doing != STARTS_UP)
                slave->cr |= start;
            else
                nh_fault(p, "ADC%d starts a conversion with ADC%d before ADRDY of that is set (RM 21.4.9)", n + 1,
                         n + 2);
        }
    }
    if (orders & (ADSTART | JADSTART)) {
        if (!(a->cr & ADEN) || a->doing == STARTS_UP) {
            nh_fault(p, "a conversion of ADC%d starts before ADRDY is set (RM 21.4.9)", n + 1);
            orders &= ~(ADSTART | JADSTART);
        }
        if ((a->cfgr & JAUTO) && (orders & JADSTART))
            nh_fault(p, "JADSTART of ADC%d is set along with JAUTO (RM 21.4.19)", n + 1);
        if ((orders & JADSTART) && queue_on(a) && !trigger_polarity(c, n, INJECTED))
            nh_fault(p, "ADC%d cannot start an injected group by software while its queue is on (RM 21.4.18)", n + 1);
    }
    a->cr |= orders & (ADSTART | JADSTART);
    if ((orders & JADSTART) && !trigger_polarity(c, n, INJECTED) && !queue_on(a))
        adc_begin(p, c, n, INJECTED);
    if ((orders & ADSTART) && !trigger_polarity(c, n, REGULAR))
        adc_begin(p, c, n, REGULAR);
    /* The converter stops within a few clocks, here at once. */
    if ((value & ADSTP) && (old & ADSTART))
        for (int i = n; i <= (together(c, n, REGULAR) ? n + 1 : n); i++) {
            adc *stops = &c->adc[i];
            stops->cr &= ~ADSTART;
            if (stops->cfgr & JAUTO)
                stops->left[INJECTED] = stops->rank[INJECTED] = 0;
            adc_stop(p, c, i, REGULAR);
        }
    if ((value & JADSTP) && (old & JADSTART))
        for (int i = n; i <= (together(c, n, INJECTED) ? n + 1 : n); i++) {
            c->adc[i].cr &= ~JADSTART;
            adc_stop(p, c, i, INJECTED);
            context_used(&c->adc[i]);
        }
    if ((orders & ADDIS) && (old & ADEN)) {
        if (a->cr & (ADSTART | JADSTART))
            nh_fault(p, "ADC%d is disabled while ADSTART or JADSTART is set (RM 21.4.9)", n + 1);
        a->cr &= ~(ADEN | ADSTART | JADSTART);
        a->doing = RESTS;
        memset(a->left, 0, sizeof a->left);
        memset(a->rank, 0, sizeof a->rank);
        a->sum = a->taken = 0;
        wait_cycle(c, WAIT_ADC1 + n, NEVER);
        context_used(a);
    }
    adc_listens_anew(p, c);
}

static void write_adc_cfgr(nh_part *p, chip *c, int n, uint32_t value) {
    adc *a = &c->adc[n];
    bool pair = n < 4 && (c->adc_ccr[n / 2] & 31);
    if (pair && (n & 1))
        value = (value & ~SHARED) | (c->adc[n - 1].cfgr & SHARED);
    calm(p, a, n, ADSTART | JADSTART, "ADC_CFGR");
    if (value & AUTDLY)
        refuse(p, "the auto-delayed mode of the ADC (AUTDLY)");
    if ((value & CONT) && (value & DISCEN))
        nh_fault(p, "CONT and DISCEN of ADC%d are set together (RM 21.4.20)", n + 1);
    if ((value & JAUTO) && (value & (DISCEN | JDISCEN)))
        nh_fault(p, "JAUTO of ADC%d goes with no discontinuous mode (RM 21.4.20)", n + 1);
    /* 21.7.4: a change of JQDIS empties the queue. */
    if ((value ^ a->cfgr) & JQDIS) {
        a->jsqr = 0;
        a->contexts = 0;
    }
    if (!(value & DMAEN))
        a->asks = false;
    a->frozen = false;
    a->cfgr = value & ~BIT(2);
    if (pair && !(n & 1)) {
        a[1].frozen = false;
        a[1].cfgr = (a[1].cfgr & ~SHARED) | (value & SHARED);
    }
}

/* 21.4.21: the first context counts at once, the second waits, a third is lost. */
static void write_jsqr(nh_part *p, adc *a, int n, uint32_t value) {
    value &= 0xfbefbfff;
    if (!queue_on(a)) {
        calm(p, a, n, JADSTART, "ADC_JSQR");
        a->jsqr = value;
    } else if (!a->contexts) {
        a->jsqr = value;
        a->contexts = 1;
    } else if (a->contexts == 1) {
        a->next_jsqr = value;
        a->contexts = 2;
    } else {
        a->isr |= JQOVF;
    }
}

/* Table 176 and the text above it */
static void write_oversampling(nh_part *p, const adc *a, int n, uint32_t value) {
    if (!(value & (ROVSE | JOVSE)))
        return;
    bool both = (value & ROVSE) && (value & JOVSE), chained = a->cfgr & JAUTO;
    if ((value >> 5 & 15) > 8)
        nh_fault(p, "OVSS of ADC%d shifts by more than 8 bits (RM 21.7.5)", n + 1);
    if ((value & ROVSE) && (value & TROVS) && (both ? !chained : !(value & ROVSM)))
        nh_fault(p, "ADC%d cannot oversample with a trigger for each conversion in this mode (RM table 176)", n + 1);
    if (chained && !both)
        nh_fault(p, "with JAUTO ADC%d oversamples both groups or none (RM 21.4.29)", n + 1);
    if (value & GCOMP)
        refuse(p, "oversampling along with the gain compensation (GCOMP in ADC_CFGR2)");
}

static void adc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    adc *a = &c->adc[n];
    uint32_t word = reg & ~3u, *to = adc_register(a, word);
    if (!to) {
        no_register(p, blocks[B_ADC1 + n].name, reg);
        return;
    }
    value = merged(word == ADC_ISR ? 0 : *to, value, reg & 3, bytes);
    switch (word) {
    case ADC_ISR:
        a->isr &= ~value;
        if (value & EOC)
            data_taken(p, c, n);
        break;
    case ADC_IER:
        a->ier = value & 0x7ff;
        break;
    case ADC_CR:
        write_adc_cr(p, c, n, value);
        break;
    case ADC_CFGR:
        write_adc_cfgr(p, c, n, value);
        break;
    case ADC_CFGR2:
        calm(p, a, n, (value ^ a->cfgr2) & (ROVSE | JOVSE) ? ADSTART | JADSTART : ADSTART, "ADC_CFGR2");
        write_oversampling(p, a, n, value);
        if (value & (BIT(25) | BIT(26) | BIT(27)))
            refuse(p, "sampling until a trigger (BULB and SMPTRIG in ADC_CFGR2)");
        a->cfgr2 = value & 0x0e0107ff;
        break;
    case ADC_JSQR:
        write_jsqr(p, a, n, value);
        adc_listens_anew(p, c);
        break;
    case ADC_CALFACT:
        if (!(a->cr & ADEN))
            nh_fault(p, "ADC_CALFACT of ADC%d is written while it is off (RM 21.4.8)", n + 1);
        calm(p, a, n, ADSTART | JADSTART, "ADC_CALFACT");
        a->calfact = value & 0x7f007f;
        a->calibrated = true;
        break;
    case ADC_DIFSEL:
        if (a->cr & ADEN)
            nh_fault(p, "ADC_DIFSEL of ADC%d is written while it is on (RM 21.4.7)", n + 1);
        a->difsel = value & 0x7ffff;
        break;
    case ADC_DR:
    case ADC_JDR1:
    case ADC_JDR1 + 4:
    case ADC_JDR1 + 8:
    case ADC_JDR4:
        break; /* read-only */
    case ADC_TR1:
    case ADC_TR1 + 4:
    case ADC_TR3:
        *to = value & (word == ADC_TR1 ? 0x0fff7fff : 0x00ff00ff);
        break;
    case ADC_SMPR1:
    case ADC_SMPR2:
        calm(p, a, n, ADSTART | JADSTART, "ADC_SMPRx");
        *to = value & (word == ADC_SMPR1 ? 0xbfffffff : 0x07ffffff);
        break;
    default:
        calm(p, a, n, ADSTART | (word < ADC_OFR1 ? 0 : JADSTART), "a register");
        *to = value & (word == ADC_SQR1    ? 0x1f7df7cf
                       : word == ADC_SQR4  ? 0x7df
                       : word < ADC_DR     ? 0x1f7df7df
                       : word < ADC_JDR1   ? 0xff000fff
                       : word == ADC_GCOMP ? 0x3fff
                                           : 0x7ffff);
    }
    adc_irqs(p, c, n);
}

static const block_kind adc_kind = {.read = adc_read, .write = adc_write, .reset = adc_reset, .clock = adc_clock};

/* ------------------------------------------------------- common registers */

enum { ADC_CSR = 0x00, ADC_CCR = 0x08, ADC_CDR = 0x0c };

static uint32_t adc_common_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    uint32_t word = reg & ~3u, value = 0;
    if (word == ADC_CSR)
        value = c->adc[2 * n].isr | c->adc[2 * n + 1].isr << 16; /* RM 21.8.1 leaves ADC5 out */
    else if (word == ADC_CCR)
        value = c->adc_ccr[n];
    else if (word != ADC_CDR)
        no_register(p, common_names[n], reg);
    if (word == ADC_CDR) {
        const adc *a = &c->adc[2 * n];
        if (!(c->adc_ccr[n] & 31))
            nh_fault(p, "%s_CDR is read, but it has data only while two converters work together (RM 21.8.3)",
                     common_names[n]);
        value = a[1].dr << 16 | (joint_dma(c, 2 * n) == 3 ? (a[1].dr & 0xff) << 8 | (a->dr & 0xff) : a->dr);
        data_taken(p, c, 2 * n);
        data_taken(p, c, 2 * n + 1);
    } else {
        stays(p, c, NEVER);
    }
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void adc_common_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    uint32_t word = reg & ~3u;
    if (word != ADC_CCR) {
        if (word != ADC_CSR && word != ADC_CDR)
            no_register(p, common_names[n], reg);
        return;
    }
    value = merged(c->adc_ccr[n], value, reg & 3, bytes);
    uint32_t running = 0;
    for (int i = 0; i < ADCS; i++)
        running |= family(i) == n ? c->adc[i].cr & (ADEN | ADCAL) : 0;
    uint32_t dual = value & 31, change = value ^ c->adc_ccr[n];
    adc *master = &c->adc[2 * n];
    if (dual == 2 || dual == 3 || dual == 7 || dual == 9)
        refuse(p, "two converters that take turns (DUAL in ADCx_CCR, interleaved mode and alternate trigger)");
    else if (dual && dual != 1 && dual != 5 && dual != 6)
        nh_fault(p, "DUAL in ADCx_CCR is set to a reserved value");
    if ((value >> 14 & 3) == 1)
        nh_fault(p, "MDMA in ADCx_CCR is set to a reserved value");
    if ((change & 0x3f0f1f) && running)
        nh_fault(p, "DUAL, DELAY, CKMODE or PRESC in ADCx_CCR changes while a converter is on (RM 21.8.2)");
    if ((change & 0xe000) && ((master->cr | master[1].cr) & ADSTART))
        nh_fault(p, "MDMA or DMACFG in ADCx_CCR changes while ADSTART is set (RM 21.8.2)");
    if ((value >> 18 & 15) > 11)
        nh_fault(p, "PRESC in ADCx_CCR is set to a reserved value");
    if ((value >> 16 & 3) == 1 && (c->rcc.cfgr >> 4 & 8))
        nh_fault(p, "CKMODE 01b needs HCLK undivided from SYSCLK (RM 21.4.3)");
    c->adc_ccr[n] = value & 0x01ffef1f;
    if (dual)
        master[1].cfgr = (master[1].cfgr & ~SHARED) | (master->cfgr & SHARED);
    if (change & 0xe01f)
        master->frozen = master[1].frozen = master->asks = master[1].asks = false;
    for (int i = 0; i < ADCS; i++)
        if (family(i) == n)
            adc_clock(p, c, i);
}

static void adc_common_reset(nh_part *p, chip *c, int n) {
    (void)p;
    c->adc_ccr[n] = 0;
}

static const block_kind adc_common_kind = {
    .read = adc_common_read, .write = adc_common_write, .reset = adc_common_reset};
