/* adc_g0.c - the 12-bit converter of an STM32G0: RM0444 chapter 15, which the citations here mean.
 *
 * Its clock is counted in femtoseconds from the start of the first conversion of a row, so that nothing
 * is lost by rounding to cycles of HCLK. The voltage is taken at the end of the sampling time, as if
 * the source had charged the capacitor completely by then. The few clocks that a result needs into its
 * register (DS table 59, WLATENCY) are left out. */

enum {
    ADC_ISR = 0x00,
    ADC_IER = 0x04,
    ADC_CR = 0x08,
    ADC_CFGR1 = 0x0c,
    ADC_CFGR2 = 0x10,
    ADC_SMPR = 0x14,
    ADC_AWD1TR = 0x20,
    ADC_AWD2TR = 0x24,
    ADC_CHSELR = 0x28,
    ADC_AWD3TR = 0x2c,
    ADC_DR = 0x40,
    ADC_AWD2CR = 0xa0,
    ADC_AWD3CR = 0xa4,
    ADC_CALFACT = 0xb4,
    ADC_CCR = 0x308,
};
/* ISR and IER */
#define ADRDY BIT(0)
#define EOSMP BIT(1)
#define EOC BIT(2)
#define EOS BIT(3)
#define OVR BIT(4)
#define AWD(n) BIT(7 + (n))
#define EOCAL BIT(11)
#define CCRDY BIT(13)
#define ADC_FLAGS 0x2b9fu
/* CR */
#define ADEN BIT(0)
#define ADDIS BIT(1)
#define ADSTART BIT(2)
#define ADSTP BIT(4)
#define ADVREGEN BIT(28)
#define ADCAL BIT(31)
/* CFGR1 */
#define DMAEN BIT(0)
#define DMACFG BIT(1)
#define SCANDIR BIT(2)
#define ALIGN BIT(5)
#define OVRMOD BIT(12)
#define CONT BIT(13)
#define WAIT_MODE BIT(14)
#define AUTOFF BIT(15)
#define DISCEN BIT(16)
#define CHSELRMOD BIT(21)
#define AWD1SGL BIT(22)
#define AWD1EN BIT(23)
/* CFGR2 */
#define OVSE BIT(0)
#define LFTRIG BIT(29)
/* CCR */
#define VREFEN BIT(22)
#define TSEN BIT(23)
#define VBATEN BIT(24)

/* `doing` */
enum { RESTS, CALIBRATES, STARTS_UP, CONVERTS };
/* In clocks: DS table 59, tCAL, and tSTAB, whose conversion cycles are taken for the shortest, 14 clocks */
enum { CALIBRATION = 82, POWER_UP = 2 * 14 };
#define REGULATOR (20 * NH_US) /* DS table 59, tADCVREG_STUP */
#define REST (100 * NH_US)     /* tIDLE there */
/* Clocks from a new selection of channels to CCRDY. Not published, so an assumption. */
enum { SELECTION = 4 };
/* What a calibration ought to find: not published, so an assumption. A converter that has another
 * factor is wrong by the difference in steps, which is an assumption as well. */
enum { FACTOR = 0x40 };
enum { CHANNEL_SENSOR = 12, CHANNEL_REFERENCE, CHANNEL_BATTERY, CHANNELS = 19 };

/* Table 73: timers that this chip has. The last one is line 11 of EXTI. */
typedef struct adc_trigger {
    uint8_t timer; /* block + 1 */
    uint8_t what;  /* TELLS_... */
} adc_trigger;
static const adc_trigger adc_triggers[8] = {
    [0] = {B_TIM1 + 1, TELLS_TRGO2},
    [1] = {B_TIM1 + 1, 3},
    [2] = {B_TIM2 + 1, TELLS_TRGO},
    [3] = {B_TIM3 + 1, TELLS_TRGO},
};
enum { TRIGGER_LINE = 7, EXTI_LINE = 11 };
static const uint8_t adc_pads[CHANNELS] = {ADC_PADS}; /* pad + 1 of each channel */

/* ------------------------------------------------------------------ clock */

/* A clock of the converter in femtoseconds, 15.3.5 */
static uint64_t adc_clock_fs(const chip *c) {
    static const uint16_t dividers[16] = {1, 2, 4, 6, 8, 10, 12, 16, 32, 64, 128, 256};
    static const uint8_t halves[] = {0, 2, 4, 1}; /* PCLK is divided by */
    uint32_t mode = c->adc[0].cfgr2 >> 30;
    if (mode)
        return c->rcc.pclk[0] * halves[mode];
    return kernel_fs(c, B_ADC1) * dividers[c->adc_ccr[0] >> 18 & 15];
}

/* DS table 59, fADC and ts */
static void check_adc_clock(nh_part *p, const chip *c) {
    uint64_t clock = adc_clock_fs(c);
    if (!clock) {
        nh_fault(p, "the ADC has no clock: neither CKMODE in ADC_CFGR2 nor ADCSEL in RCC_CCIPR selects one that runs");
        return;
    }
    double mhz = 1e9 / (double)clock, most = c->pwr.range2 ? 16 : 35;
    if (mhz > 1.02 * most || mhz < 0.137)
        nh_fault(p, "the ADC runs at %.2f MHz, but 0.14 to %.0f MHz are allowed here (DS table 59)", mhz, most);
}

/* Rings when so many femtoseconds more have gone by since `begun`. */
static void adc_wait(chip *c, uint64_t fs) {
    adc *a = &c->adc[0];
    a->span += fs;
    uint64_t cycle = c->rcc.hclk;
    wait_cycle(c, WAIT_ADC1, a->span && cycle ? a->begun + (a->span + cycle - 1) / cycle : NEVER);
}

static void adc_begins(nh_part *p, chip *c, int what, uint64_t fs) {
    adc *a = &c->adc[0];
    a->doing = (uint8_t)what;
    a->begun = c->cycle;
    a->span = 0;
    check_adc_clock(p, c);
    adc_wait(c, fs);
}

static void adc_irqs(nh_part *p, chip *c) {
    irq_line(p, c, IRQ_ADC1, c->adc[0].isr & c->adc[0].ier);
    dma_ask(p, c, DMA_ADC1, c->adc[0].asks);
}

/* --------------------------------------------------------------- channels */

/* 15.3.8: the channel at a place in the sequence, or -1 behind its end */
static int channel_at(const adc *a, int rank) {
    if (a->cfgr1 & CHSELRMOD) {
        for (int i = 0; i <= rank && i < 8; i++) {
            uint32_t channel = a->chselr >> 4 * i & 15;
            if (channel == 15)
                return -1;
            if (i == rank)
                return (int)channel;
        }
        return -1;
    }
    for (int i = 0; i < CHANNELS; i++) {
        int channel = a->cfgr1 & SCANDIR ? CHANNELS - 1 - i : i;
        if ((a->chselr >> channel & 1) && !rank--)
            return channel;
    }
    return -1;
}

/* 15.12.6, in halves of a clock */
static uint32_t sampling_halves(const adc *a, int channel) {
    static const uint16_t halves[] = {3, 7, 15, 25, 39, 79, 159, 321};
    return halves[a->smpr >> (a->smpr >> (8 + channel) & 1 ? 4 : 0) & 7];
}

static double adc_volts(nh_part *p, const chip *c, int channel) {
    int pad = adc_pads[channel] - 1;
    if (pad >= 0 && bonded(c, pad)) {
        if (pad_mode(c, pad) != MODE_ANALOG)
            nh_fault(p, PAD_FORMAT " is converted, but it is not in analog mode (RM 7.3.13)", PAD_NAME(pad));
        return nh_volts(p, c->pin_of[pad]);
    }
    uint32_t on = c->adc_ccr[0];
    if (channel == CHANNEL_SENSOR && (on & TSEN)) /* DS table 63; the die is as warm as the air. */
        return 0.76 + 0.0025 * (nh_ambient(p) - 30);
    if (channel == CHANNEL_REFERENCE && (on & VREFEN))
        return nh_stimulus(p, STIM_REFERENCE);
    if (channel == CHANNEL_BATTERY && (on & VBATEN))
        return nh_volts(p, PIN_VBAT) / 3;
    nh_fault(p, "the ADC converts channel %d, which leads nowhere on this chip as it is set up", channel);
    return 0;
}

/* The input is taken now. */
static void take_sample(nh_part *p, chip *c, int channel) {
    adc *a = &c->adc[0];
    double code = adc_volts(p, c, channel) / nh_volts(p, PIN_VREF) * 4096 + 0.5 + FACTOR - a->calfact;
    /* 15.4.2: fewer bits are the upper ones. */
    uint32_t left_out = 2 * (a->cfgr1 >> 3 & 3);
    uint32_t whole = code <= 0 || !(code == code) ? 0 : code >= 4095 ? 4095 : (uint32_t)code;
    int pad = adc_pads[channel] - 1;
    a->code =
        nh_converted(p, pad >= 0 && bonded(c, pad) ? c->pin_of[pad] : PIN_VREF, whole >> left_out, 4095u >> left_out)
        << left_out;
}

/* Samples the channel whose turn it is. */
static void convert(nh_part *p, chip *c, uint64_t latency) {
    adc *a = &c->adc[0];
    int channel = channel_at(a, a->rank);
    if (channel < 0) {
        nh_fault(p, "the ADC is started without a channel (CHSELR)");
        a->cr &= ~ADSTART;
        return;
    }
    uint32_t halves = sampling_halves(a, channel);
    if (halves == 3 && nh_volts(p, PIN_VDD) < 2)
        nh_fault(p, "a sampling time of 1.5 clocks needs a supply of the ADC above 2 V (DS table 59)");
    a->sampled = false;
    if (a->doing != CONVERTS)
        adc_begins(p, c, CONVERTS, latency);
    adc_wait(c, halves * adc_clock_fs(c) / 2);
}

/* DS table 59, tLATR: of the 2 to 3 clocks of an asynchronous one, the middle */
static uint64_t adc_latency(const chip *c) {
    static const uint8_t halves[] = {0, 13, 25, 7}; /* of PCLK */
    uint32_t mode = c->adc[0].cfgr2 >> 30;
    uint64_t wakes = c->adc[0].cfgr2 & LFTRIG ? adc_clock_fs(c) : 0; /* 15.4.6 */
    return wakes + (mode ? c->rcc.pclk[0] * halves[mode] / 2 : adc_clock_fs(c) * 5 / 2);
}

/* A start by software or by a trigger; one that comes while the converter works does nothing (15.4). */
static void adc_start(nh_part *p, chip *c) {
    const adc *a = &c->adc[0];
    if (a->doing != RESTS)
        return;
    if (!(a->cfgr2 & LFTRIG) && c->now - a->rested > REST)
        nh_fault(p,
                 "a conversion starts %.0f us after the ADC became free: beyond 100 us its result is not certain, "
                 "unless LFTRIG in ADC_CFGR2 is set (RM 15.4.6, tIDLE in DS table 59)",
                 (double)(c->now - a->rested) / NH_US);
    convert(p, c, adc_latency(c));
}

/* --------------------------------------------------------------- triggers */

static uint32_t trigger_polarity(const adc *a) {
    return a->cfgr1 >> 10 & 3;
}

static bool awaits(const adc *a) {
    return (a->cr & ADSTART) && trigger_polarity(a);
}

static adc_trigger trigger_selected(const adc *a) {
    return adc_triggers[a->cfgr1 >> 6 & 7];
}

static void adc_hears(nh_part *p, chip *c, int timer, int what, uint32_t edges) {
    const adc *a = &c->adc[0];
    adc_trigger from = trigger_selected(a);
    if (awaits(a) && from.timer == traits[timer].block + 1 && from.what == what && (edges & trigger_polarity(a)))
        adc_start(p, c);
}

static uint32_t adc_listens(const chip *c, int timer) {
    adc_trigger from = trigger_selected(&c->adc[0]);
    return awaits(&c->adc[0]) && from.timer == traits[timer].block + 1 ? BIT(from.what) : 0;
}

/* A line of EXTI has seen its edge: a pulse, so that the polarity does not matter. */
static void adc_line(nh_part *p, chip *c, int line) {
    if (line == EXTI_LINE && awaits(&c->adc[0]) && (c->adc[0].cfgr1 >> 6 & 7) == TRIGGER_LINE)
        adc_start(p, c);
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

/* ---------------------------------------------------------------- results */

static void adc_stops(chip *c) {
    adc *a = &c->adc[0];
    a->rank = 0;
    if (a->doing != CONVERTS)
        return;
    a->doing = RESTS;
    a->rested = c->now;
    wait_cycle(c, WAIT_ADC1, NEVER);
}

/* 15.7: the watchdogs compare all twelve bits. */
static void watch_levels(adc *a, int channel) {
    bool first = (a->cfgr1 & AWD1EN) && (!(a->cfgr1 & AWD1SGL) || (int)(a->cfgr1 >> 26 & 31) == channel);
    bool guarded[3] = {first, a->awdcr[0] >> channel & 1, a->awdcr[1] >> channel & 1};
    for (int i = 0; i < 3; i++)
        if (guarded[i] && (a->code < (a->tr[i] & 0xfff) || a->code > (a->tr[i] >> 16 & 0xfff)))
            a->isr |= AWD(i);
}

/* Figure 44 */
static uint32_t adc_result(const adc *a) {
    uint32_t drop = 2 * (a->cfgr1 >> 3 & 3), value = a->code >> drop;
    if (!(a->cfgr1 & ALIGN))
        return value;
    return drop == 6 ? value << 2 : value << (4 + drop);
}

static void conversion_over(nh_part *p, chip *c) {
    adc *a = &c->adc[0];
    int channel = channel_at(a, a->rank++);
    watch_levels(a, channel);
    /* 15.5.2 */
    if (a->isr & EOC)
        a->isr |= OVR;
    if (!(a->isr & OVR) || (a->cfgr1 & OVRMOD))
        a->dr = adc_result(a);
    a->isr |= EOC;
    a->asks = (a->cfgr1 & DMAEN) && !(a->isr & OVR);
    bool over = channel_at(a, a->rank) < 0;
    if (over) {
        a->isr |= EOS;
        a->rank = 0;
    }
    if ((over && (a->cfgr1 & CONT)) || (!over && !(a->cfgr1 & DISCEN))) {
        convert(p, c, 0);
        return;
    }
    a->doing = RESTS;
    a->rested = c->now;
    if (!trigger_polarity(a)) /* 15.3.12 */
        a->cr &= ~ADSTART;
}

/* 15.5.5, "DMA one shot mode": the last transfer has been made. */
static void adc_moved(nh_part *p, chip *c, int request) {
    adc *a = &c->adc[0];
    if (request != DMA_ADC1 || !(a->cfgr1 & DMAEN) || (a->cfgr1 & DMACFG))
        return;
    a->cr &= ~ADSTART;
    adc_stops(c);
    adc_listens_anew(p, c);
}

static void adc_due(nh_part *p, chip *c, int n) {
    (void)n;
    adc *a = &c->adc[0];
    if (a->doing == CALIBRATES) {
        a->cr &= ~ADCAL;
        a->calfact = a->dr = FACTOR - 1; /* 15.3.3: software has to add the one that is missing. */
        a->isr |= EOCAL;
        a->doing = RESTS;
    } else if (a->doing == STARTS_UP) {
        a->isr |= ADRDY;
        a->doing = RESTS;
        a->rested = c->now;
    } else if (a->doing == CONVERTS && !a->sampled) {
        static const uint8_t halves[] = {25, 21, 17, 13}; /* table 76 */
        a->sampled = true;
        take_sample(p, c, channel_at(a, a->rank));
        a->isr |= EOSMP;
        adc_wait(c, halves[a->cfgr1 >> 3 & 3] * adc_clock_fs(c) / 2);
    } else if (a->doing == CONVERTS) {
        conversion_over(p, c);
    }
    adc_irqs(p, c);
}

/* The new selection of channels has reached the converter. */
static void adc_selected(nh_part *p, chip *c, int n) {
    (void)n;
    c->adc[0].isr |= CCRDY;
    adc_irqs(p, c);
}

/* -------------------------------------------------------------- registers */

static void adc_reset(nh_part *p, chip *c, int n) {
    (void)n;
    c->adc[0] = (adc){.tr = {0x0fff0000, 0x0fff0000, 0x0fff0000}};
    c->adc_ccr[0] = 0;
    wait_cycle(c, WAIT_ADC1, NEVER);
    wait_cycle(c, WAIT_ADC_SELECTED, NEVER);
    adc_irqs(p, c);
}

static void adc_clock(nh_part *p, chip *c, int n) {
    (void)n;
    adc *a = &c->adc[0];
    uint64_t clock = adc_clock_fs(c);
    if (a->doing != RESTS && a->clock && a->clock != clock)
        nh_fault(p, "the clock of the ADC changes while it is at work");
    a->clock = clock;
}

static uint32_t *adc_register(chip *c, uint32_t reg) {
    adc *a = &c->adc[0];
    switch (reg) {
    case ADC_ISR:
        return &a->isr;
    case ADC_IER:
        return &a->ier;
    case ADC_CR:
        return &a->cr;
    case ADC_CFGR1:
        return &a->cfgr1;
    case ADC_CFGR2:
        return &a->cfgr2;
    case ADC_SMPR:
        return &a->smpr;
    case ADC_AWD1TR:
        return &a->tr[0];
    case ADC_AWD2TR:
        return &a->tr[1];
    case ADC_AWD3TR:
        return &a->tr[2];
    case ADC_CHSELR:
        return &a->chselr;
    case ADC_DR:
        return &a->dr;
    case ADC_AWD2CR:
        return &a->awdcr[0];
    case ADC_AWD3CR:
        return &a->awdcr[1];
    case ADC_CALFACT:
        return &a->calfact;
    case ADC_CCR:
        return &c->adc_ccr[0];
    }
    return NULL;
}

static uint32_t adc_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    uint32_t word = reg & ~3u;
    const uint32_t *from = adc_register(c, word);
    if (!from) {
        no_register(p, "ADC1", reg);
        return 0;
    }
    uint32_t value = *from;
    if (word != ADC_DR) {
        stays(p, c, NEVER);
    } else if (c->adc[0].isr & EOC) {
        c->adc[0].isr &= ~EOC;
        c->adc[0].asks = false;
        adc_irqs(p, c);
    }
    return value >> 8 * (reg & 3) & lanes(bytes);
}

/* 15.3.7: "There is no hardware protection preventing software from making write operations forbidden" */
static void calm(nh_part *p, const adc *a, uint32_t unless, const char *what) {
    if (a->cr & unless)
        nh_fault(p, "%s is written while %s is set (RM 15.3.7)", what, unless & ADEN ? "ADEN" : "ADSTART");
}

static void adc_selects(nh_part *p, chip *c) {
    uint64_t clock = adc_clock_fs(c), cycle = c->rcc.hclk;
    (void)p;
    c->adc[0].rank = 0;
    wait_cycle(c, WAIT_ADC_SELECTED, c->cycle + (clock && cycle ? SELECTION * clock / cycle + 1 : SELECTION));
}

static void write_adc_cr(nh_part *p, chip *c, uint32_t value) {
    adc *a = &c->adc[0];
    uint32_t old = a->cr, orders = value & ~old & (ADEN | ADDIS | ADSTART | ADSTP | ADCAL);
    if ((value ^ old) & ADVREGEN) {
        if (old & ~ADVREGEN)
            nh_fault(p, "ADVREGEN changes while the ADC is on (RM 15.3.2)");
        a->cr = (old & ~ADVREGEN) | (value & ADVREGEN);
        a->steady = c->now + REGULATOR;
    }
    if ((orders & (ADCAL | ADEN)) && (!(a->cr & ADVREGEN) || c->now < a->steady))
        nh_fault(p, "the ADC is calibrated or enabled before its regulator has been on for 20 us (RM 15.3.2)");
    if (orders & ADCAL) {
        if (old & ADEN || a->cfgr1 & (DMAEN | AUTOFF)) {
            nh_fault(p, "the ADC is calibrated while ADEN, DMAEN or AUTOFF is set (RM 15.3.3)");
        } else {
            a->cr |= ADCAL;
            adc_begins(p, c, CALIBRATES, CALIBRATION * adc_clock_fs(c));
        }
    }
    if (orders & ADEN) {
        if (a->cr & ADCAL) {
            nh_fault(p, "ADEN is set while the ADC is calibrated (RM 15.12.3)");
        } else {
            a->cr |= ADEN;
            adc_begins(p, c, STARTS_UP, POWER_UP * adc_clock_fs(c));
        }
    }
    if (orders & ADSTART) {
        if (!(old & ADEN) || a->doing == STARTS_UP) {
            nh_fault(p, "a conversion starts before ADRDY is set (RM 15.3.4)");
        } else if (c->due[WAIT_ADC_SELECTED] != NEVER) {
            nh_fault(p, "ADSTART is set before CCRDY has come for the new channels, and is lost (RM 15.3.12)");
        } else {
            a->cr |= ADSTART;
            if (!trigger_polarity(a))
                adc_start(p, c);
        }
    }
    /* The converter stops within a few clocks, here at once. */
    if ((value & ADSTP) && (old & ADSTART)) {
        a->cr &= ~ADSTART;
        adc_stops(c);
    }
    if ((orders & ADDIS) && (old & ADEN)) {
        if (a->cr & ADSTART)
            nh_fault(p, "the ADC is disabled while ADSTART is set (RM 15.3.4)");
        a->cr &= ~(ADEN | ADSTART);
        adc_stops(c);
        a->doing = RESTS;
        wait_cycle(c, WAIT_ADC1, NEVER);
    }
    adc_listens_anew(p, c);
}

static void write_adc_cfgr1(nh_part *p, chip *c, uint32_t value) {
    adc *a = &c->adc[0];
    uint32_t old = a->cfgr1;
    /* RES needs ADEN = 0, the others ADSTART = 0 (15.12.4). */
    calm(p, a, (value ^ old) & 0x18 ? ADEN : ADSTART, "ADC_CFGR1");
    if (value & (WAIT_MODE | AUTOFF))
        refuse(p, "the wait mode and the auto-off mode of the ADC (WAIT and AUTOFF in ADC_CFGR1)");
    if ((value & CONT) && (value & DISCEN))
        nh_fault(p, "CONT and DISCEN of the ADC are set together (RM 15.4.1)");
    if ((value >> 10 & 3) && (value >> 6 & 7) != TRIGGER_LINE && !adc_triggers[value >> 6 & 7].timer)
        nh_fault(p, "the trigger %u of the ADC comes from a timer that this chip does not have (RM table 73)",
                 (unsigned)(value >> 6 & 7));
    a->cfgr1 = value & 0x7ce13fff;
    if ((value ^ old) & (SCANDIR | CHSELRMOD))
        adc_selects(p, c);
    adc_listens_anew(p, c);
}

static void adc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    adc *a = &c->adc[0];
    uint32_t word = reg & ~3u, *to = adc_register(c, word);
    if (!to) {
        no_register(p, "ADC1", reg);
        return;
    }
    value = merged(word == ADC_ISR ? 0 : *to, value, reg & 3, bytes);
    switch (word) {
    case ADC_ISR:
        a->isr &= ~value;
        if (value & EOC)
            a->asks = false;
        break;
    case ADC_IER:
        a->ier = value & ADC_FLAGS;
        break;
    case ADC_CR:
        write_adc_cr(p, c, value);
        break;
    case ADC_CFGR1:
        write_adc_cfgr1(p, c, value);
        break;
    case ADC_CFGR2:
        calm(p, a, ADEN, "ADC_CFGR2");
        if (value & OVSE)
            refuse(p, "oversampling by the ADC (OVSE in ADC_CFGR2)");
        if (value >> 30 == 3 && c->rcc.hclk != c->rcc.pclk[0])
            nh_fault(p, "CKMODE 11b needs PCLK undivided (RM 15.3.5)");
        a->cfgr2 = value & (3u << 30 | LFTRIG | 0x3fd);
        adc_clock(p, c, 0);
        break;
    case ADC_SMPR:
        calm(p, a, ADSTART, "ADC_SMPR");
        a->smpr = value & 0x07ffff77;
        break;
    case ADC_AWD1TR:
    case ADC_AWD2TR:
    case ADC_AWD3TR:
        *to = value & 0x0fff0fff;
        break;
    case ADC_CHSELR:
        calm(p, a, ADSTART, "ADC_CHSELR");
        a->chselr = a->cfgr1 & CHSELRMOD ? value : value & 0x7ffff;
        adc_selects(p, c);
        break;
    case ADC_DR:
        nh_fault(p, "ADC_DR can only be read (RM 15.12.12)");
        break;
    case ADC_AWD2CR:
    case ADC_AWD3CR:
        calm(p, a, ADSTART, "ADC_AWDxCR");
        *to = value & 0x7ffff;
        break;
    case ADC_CALFACT:
        if (!(a->cr & ADEN) || (a->cr & ADSTART))
            nh_fault(p, "ADC_CALFACT is written while the ADC is off or converts (RM 15.3.3)");
        a->calfact = value & 0x7f;
        break;
    default:
        if (((value ^ c->adc_ccr[0]) & 0x3c0000) && (a->cr & (ADEN | ADCAL)))
            nh_fault(p, "PRESC in ADC_CCR changes while the ADC is on (RM 15.12.16)");
        if ((value >> 18 & 15) > 11)
            nh_fault(p, "PRESC in ADC_CCR is set to a reserved value");
        c->adc_ccr[0] = value & 0x01fc0000;
        adc_clock(p, c, 0);
    }
    adc_irqs(p, c);
}

static const block_kind adc_kind = {.read = adc_read, .write = adc_write, .reset = adc_reset, .clock = adc_clock};
