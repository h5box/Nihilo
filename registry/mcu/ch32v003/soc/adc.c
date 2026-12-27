/* adc.c - the 10-bit converter (RM chapter 9). */

enum {
    ADC_STATR = 0x00,
    ADC_CTLR1 = 0x04,
    ADC_CTLR2 = 0x08,
    ADC_SAMPTR1 = 0x0c,
    ADC_SAMPTR2 = 0x10,
    ADC_IOFR1 = 0x14,
    ADC_IOFR4 = 0x20,
    ADC_WDHTR = 0x24,
    ADC_WDLTR = 0x28,
    ADC_RSQR1 = 0x2c,
    ADC_RSQR3 = 0x34,
    ADC_ISQR = 0x38,
    ADC_IDATAR1 = 0x3c,
    ADC_IDATAR4 = 0x48,
    ADC_RDATAR = 0x4c,
    ADC_DLYR = 0x50,
};
/* STATR */
#define AWD BIT(0)
#define EOC BIT(1)
#define JEOC BIT(2)
#define JSTRT BIT(3)
#define STRT BIT(4)
/* CTLR1 */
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
/* CTLR2 */
#define ADON BIT(0)
#define CONT BIT(1)
#define CAL BIT(2)
#define RSTCAL BIT(3)
#define ADC_DMA BIT(8)
#define ALIGN BIT(11)
#define JEXTTRIG BIT(15)
#define EXTTRIG BIT(20)
#define JSWSTART BIT(21)
#define SWSTART BIT(22)
#define ADC_STARTS (JSWSTART | SWSTART)
/* DLYR */
#define DLYVLU 0x1ffu
#define DLYSRC BIT(9)

/* `doing`; the first two are the groups REGULAR and INJECTED */
enum { CALIBRATES = 2, FORGETS, RESTS };
enum { BY_PIN = 6, BY_SOFTWARE = 7 }; /* EXTSEL and JEXTSEL */

enum {
    CONVERSION = 11, /* clocks after the sampling, so that DS table 3-23 gets its 14 */
    /* Not published: how long a calibration takes, and what it is good for. */
    FORGETTING = 4,
    CALIBRATION = 100,
    UNCALIBRATED = 12, /* steps that a converter is off before */
};
#define ADC_STABLE (7 * NH_US) /* DS table 3-23 */

static bool adc_powered(const chip *c) {
    return c->adc.ctlr2 & ADON;
}

static void adc_init(chip *c) {
    c->adc.ctlr1 = 0x02000000;
    c->adc.high = 0x3ff;
    c->adc.error = UNCALIBRATED;
    c->adc.doing = RESTS;
}

/* RM 3.4.2, ADCPRE: cycles of HCLK per clock of the converter */
static uint64_t adc_divider(uint32_t cfgr0) {
    uint32_t base = 2 * ((cfgr0 >> 14 & 3) + 1);
    return cfgr0 & BIT(13) ? base << ((cfgr0 >> 11 & 3) + 1) : base;
}

/* DS table 3-23: the clock allowed depends on the supply. */
static void check_adc_clock(nh_part *p, chip *c) {
    double mhz = hclk(c) / 1e6 / (double)adc_divider(c->cfgr0), volts = nh_volts(p, PIN_VDD);
    double most = volts >= 4.5 ? 24 : volts >= 3.2 ? 12 : 6;
    if (mhz > 1.03 * most || mhz < 0.97)
        nh_fault(p, "the ADC runs at %.2f MHz, but 1 to %.0f MHz are allowed at %.2f V (DS table 3-23)", mhz, most,
                 volts);
}

static void adc_clock_changes(nh_part *p, chip *c, uint32_t cfgr0) {
    bool works = c->adc.doing != RESTS || c->due[WAIT_ADC_DELAY] != NEVER;
    if (works && adc_divider(cfgr0) != adc_divider(c->cfgr0))
        nh_fault(p, "ADCPRE changes while the ADC is at work");
}

static void adc_irqs(chip *c) {
    uint32_t s = c->adc.statr, e = c->adc.ctlr1;
    irq_line(c, IRQ_ADC, ((s & EOC) && (e & EOCIE)) || ((s & JEOC) && (e & JEOCIE)) || ((s & AWD) && (e & AWDIE)));
}

/* ----------------------------------------------------------------- groups */

/* RM table 9-5: without SCAN and outside of the intermittent mode a group is one channel. */
static int group_length(const chip *c, int group) {
    if (!(c->adc.ctlr1 & (SCAN | (group == REGULAR ? DISCEN : JDISCEN))))
        return 1;
    return (int)(group == REGULAR ? c->adc.rsqr[0] >> 20 & 15 : c->adc.isqr >> 20 & 3) + 1;
}

static int channel_of(const chip *c, int group, int rank) {
    /* RM 9.3.12: a short injected group takes the last places of the register. */
    if (group == INJECTED)
        return c->adc.isqr >> (5 * (3 - (int)(c->adc.isqr >> 20 & 3) + rank)) & 31;
    return c->adc.rsqr[2 - rank / 6] >> (5 * (rank % 6)) & 31;
}

static uint64_t sampling_clocks(const chip *c, int channel) {
    static const uint8_t clocks[] = {3, 9, 15, 30, 43, 57, 73, 241};
    uint32_t code = channel < 10 ? c->adc.samptr2 >> (3 * channel) : c->adc.samptr1 >> (3 * (channel - 10));
    return clocks[code & 7];
}

/* A voltage that is so much more than the highest a converter tells is no rounding of a divider. */
#define ABOVE_RANGE 1.02

static const uint8_t adc_pads[] = {PA2, PA1, PC4, PD2, PD3, PD5, PD6, PD4}; /* RM table 7-1 */

static double channel_volts(nh_part *p, chip *c, int channel) {
    if (channel < 8) {
        int pad = adc_pads[channel];
        if (pad_mode(c, pad) != ANALOG)
            nh_fault(p, "P%c%d is converted, but it is not an analog input (RM table 7-6)", "ACD"[pad >> 3], pad & 7);
        double volts = nh_volts(p, pin_of_pad[pad]), most = nh_volts(p, PIN_VDD);
        if (volts > ABOVE_RANGE * most)
            nh_note_once(p, "P%c%d has %.2f V, but its converter reads %.2f V at most", "ACD"[pad >> 3], pad & 7, volts,
                         most);
        return volts;
    }
    if (channel == 8)
        return nh_stimulus(p, STIM_REFERENCE);
    uint32_t quarters = (c->adc.ctlr1 >> 25 & 3) + 1; /* RM 9.3.2, CALVOL: 01b is 2/4 */
    if (channel != 9 || quarters == 1 || quarters == 4)
        nh_fault(p, "the ADC converts channel %d, which leads nowhere", channel);
    return nh_volts(p, PIN_VDD) * quarters / 4;
}

/* The input is taken now. */
static void take_sample(nh_part *p, chip *c, int channel) {
    double code = channel_volts(p, c, channel) / nh_volts(p, PIN_VDD) * 1024 + 0.5 + c->adc.error;
    c->adc.code = nh_converted(p, channel < 8 ? pin_of_pad[adc_pads[channel]] : PIN_VDD,
                               code <= 0      ? 0
                               : code >= 1023 ? 1023
                                              : (uint32_t)code,
                               1023);
}

/* RM 9.2.4: clocks that are put in between a regular and an injected conversion */
static uint32_t gap(const chip *c, int group) {
    if (!c->adc.follows || c->adc.last == group)
        return 0;
    return adc_divider(c->cfgr0) == 2 ? 2 : 1;
}

static void convert(nh_part *p, chip *c, int group) {
    check_adc_clock(p, c);
    if (c->now < c->adc.stable) {
        nh_fault(p, "a conversion starts %.1f us after ADON; the ADC needs 7 us (DS table 3-23)",
                 7 - (double)(c->adc.stable - c->now) / NH_US);
    }
    c->adc.doing = (uint8_t)group;
    c->adc.sampled = false;
    uint64_t clocks = sampling_clocks(c, channel_of(c, group, c->adc.rank[group])) + gap(c, group);
    c->adc.last = (uint8_t)group;
    c->adc.follows = true;
    wait_for(c, WAIT_ADC, c->cycle + clocks * adc_divider(c->cfgr0));
}

/* Takes up what has been left over: injected conversions go first. */
static void adc_next(nh_part *p, chip *c) {
    if (c->adc.left[INJECTED])
        convert(p, c, INJECTED);
    else if (c->adc.left[REGULAR])
        convert(p, c, REGULAR);
    else
        c->adc.doing = RESTS;
}

/* RM table 9-5 and the notes below it: what must not be combined */
static void check_modes(nh_part *p, const chip *c) {
    uint32_t one = c->adc.ctlr1, parts = one & (DISCEN | JDISCEN);
    if (parts && (one & SCAN))
        nh_fault(p, "SCAN and an intermittent mode are set together, which RM table 9-5 calls no such mode");
    if (parts == (DISCEN | JDISCEN) || (parts && (one & JAUTO)) || ((one & DISCEN) && (c->adc.ctlr2 & CONT)))
        nh_fault(p, "the intermittent mode of the ADC goes with one group only, and neither with JAUTO nor with CONT");
    if ((one & JAUTO) && (c->adc.ctlr2 & JEXTTRIG))
        nh_fault(p, "JAUTO needs JEXTTRIG off in ADC_CTLR2 (RM 9.2.4)");
}

/* Starts a group, or in intermittent mode its next part (RM 9.2.4). */
static void adc_start(nh_part *p, chip *c, int group) {
    uint32_t parts = group == REGULAR ? DISCEN : JDISCEN;
    int length = group_length(c, group), rank = c->adc.rank[group];
    if (!adc_powered(c) || c->adc.left[group])
        return;
    if (c->adc.doing == CALIBRATES || c->adc.doing == FORGETS)
        nh_fault(p, "a conversion starts while the ADC is calibrated; what comes of that is not documented");
    check_modes(p, c);
    int left = length - rank;
    if (c->adc.ctlr1 & parts) {
        int part = group == REGULAR ? (int)(c->adc.ctlr1 >> 13 & 7) + 1 : 1;
        left = left < part ? left : part;
    }
    c->adc.left[group] = (uint8_t)left;
    c->adc.statr |= group == REGULAR ? STRT : JSTRT;
    /* RM 9.2.4: an injected group interrupts a regular conversion, which is done
     * again afterwards. */
    if (c->adc.doing == RESTS || (group == INJECTED && c->adc.doing == REGULAR))
        convert(p, c, group);
}

/* RM 9.2.2: a sequence that changes while it is converted starts again. */
static void sequence_changes(nh_part *p, chip *c, int group) {
    if (!c->adc.left[group])
        return;
    c->adc.left[group] = c->adc.rank[group] = 0;
    if (c->adc.doing == group)
        c->adc.doing = RESTS;
    adc_start(p, c, group);
}

/* RM 9.3.15: one of the groups can start later than its external trigger. */
static int delayed_group(const chip *c) {
    return c->adc.dlyr & DLYSRC ? INJECTED : REGULAR;
}

static void adc_trigger(nh_part *p, chip *c, int group, int source) {
    uint32_t two = c->adc.ctlr2, on = group == REGULAR ? two & EXTTRIG : two & JEXTTRIG;
    int selected = group == REGULAR ? two >> 17 & 7 : two >> 12 & 7;
    if (!on || selected != source)
        return;
    uint32_t delay = c->adc.dlyr & DLYVLU;
    if (source == BY_SOFTWARE || !delay || delayed_group(c) != group)
        adc_start(p, c, group);
    else if (c->due[WAIT_ADC_DELAY] == NEVER)
        wait_for(c, WAIT_ADC_DELAY, c->cycle + delay * adc_divider(c->cfgr0));
    else
        nh_fault(p, "the ADC is triggered again within the delay of ADC_DLYR; what comes of that is not documented");
}

static void adc_delay_due(nh_part *p, chip *c) {
    adc_start(p, c, delayed_group(c));
}

/* RM 9.2.3: a rising edge starts the conversion. */
static void adc_pin(nh_part *p, chip *c, int group, bool high) {
    if (high && !c->adc.pins[group])
        adc_trigger(p, c, group, BY_PIN);
    c->adc.pins[group] = high;
}

/* What timer n does that starts conversions, see timer_tells_adc(). */
static uint32_t adc_listens(const chip *c, int n) {
    uint32_t two = c->adc.ctlr2, what = 0;
    if (!adc_powered(c))
        return 0;
    int regular = two & EXTTRIG ? (int)(two >> 17 & 7) - 3 * n : -1;
    int injected = two & JEXTTRIG ? (int)(two >> 12 & 7) - 2 * n : -1;
    if (regular >= 0 && regular < 3)
        what |= regular ? CCIF(regular - 1) : TRGO;
    if (injected >= 0 && injected < 2)
        what |= CCIF(2 + injected);
    return what;
}

static void adc_halt(chip *c) {
    c->adc.doing = RESTS;
    c->adc.follows = false;
    c->adc.left[0] = c->adc.left[1] = c->adc.rank[0] = c->adc.rank[1] = 0;
    wait_for(c, WAIT_ADC, NEVER);
    wait_for(c, WAIT_ADC_DELAY, NEVER);
}

/* ---------------------------------------------------------------- results */

/* Returns true if the analog watchdog ends the scan (RM 9.3.2, AWDIE). */
static bool watch_level(chip *c, int group, int channel) {
    uint32_t one = c->adc.ctlr1;
    bool on = one & (group == REGULAR ? AWDEN : JAWDEN);
    if (!on || ((one & AWDSGL) && (int)(one & 31) != channel))
        return false;
    if (c->adc.code <= c->adc.high && c->adc.code >= c->adc.low)
        return false;
    c->adc.statr |= AWD;
    return (one & (SCAN | AWDIE)) == (SCAN | AWDIE);
}

static void group_over(nh_part *p, chip *c, int group) {
    c->adc.rank[group] = 0;
    c->adc.statr |= group == REGULAR ? EOC : EOC | JEOC;
    if (group != REGULAR)
        return;
    if (c->adc.ctlr1 & JAUTO)
        adc_start(p, c, INJECTED);
    if (c->adc.ctlr2 & CONT)
        adc_start(p, c, REGULAR);
}

static void conversion_over(nh_part *p, chip *c) {
    int group = c->adc.doing, rank = c->adc.rank[group]++;
    bool left = c->adc.ctlr2 & ALIGN, ends = watch_level(c, group, channel_of(c, group, rank));
    c->adc.left[group]--;
    c->adc.doing = RESTS;
    if (group == REGULAR) {
        c->adc.data = left ? c->adc.code << 6 : c->adc.code;
        c->adc.request = c->adc.ctlr2 & ADC_DMA;
    } else {
        uint32_t difference = c->adc.code - c->adc.offset[rank];
        c->adc.injected[rank] = (left ? difference << 5 : difference) & 0xffff;
    }
    if (ends)
        adc_halt(c);
    else if (c->adc.rank[group] >= group_length(c, group))
        group_over(p, c, group);
    if (c->adc.doing == RESTS)
        adc_next(p, c);
    c->adc.follows = c->adc.doing != RESTS;
    dma_look(c);
}

static void adc_due(nh_part *p, chip *c) {
    int doing = c->adc.doing;
    if (doing == FORGETS) {
        c->adc.ctlr2 &= ~RSTCAL;
        c->adc.error = UNCALIBRATED;
    } else if (doing == CALIBRATES) {
        c->adc.ctlr2 &= ~CAL;
        c->adc.error = 0;
        c->adc.data = UNCALIBRATED;
    } else if (!c->adc.sampled) {
        c->adc.sampled = true;
        take_sample(p, c, channel_of(c, doing, c->adc.rank[doing]));
        wait_for(c, WAIT_ADC, c->cycle + CONVERSION * adc_divider(c->cfgr0));
        return;
    } else {
        conversion_over(p, c);
        adc_irqs(c);
        return;
    }
    c->adc.doing = RESTS;
    adc_next(p, c);
}

/* -------------------------------------------------------------- registers */

static void adc_reset(nh_part *p, chip *c) {
    bool regular = c->adc.pins[REGULAR], injected = c->adc.pins[INJECTED];
    memset(&c->adc, 0, sizeof c->adc);
    adc_init(c);
    c->adc.pins[REGULAR] = regular;
    c->adc.pins[INJECTED] = injected;
    adc_halt(c);
    adc_irqs(c);
    supply_current(p, c);
}

static void adc_stops(nh_part *p, chip *c) {
    if (c->adc.doing != RESTS)
        nh_fault(p, "the clock of the ADC is switched off in the middle of a conversion");
    adc_halt(c);
}

static uint32_t adc_read(nh_part *p, chip *c, uint32_t reg) {
    if (reg != ADC_RDATAR)
        stays(p, c, NEVER);
    if (reg >= ADC_IOFR1 && reg <= ADC_IOFR4)
        return c->adc.offset[(reg - ADC_IOFR1) / 4];
    if (reg >= ADC_RSQR1 && reg <= ADC_RSQR3)
        return c->adc.rsqr[(reg - ADC_RSQR1) / 4];
    if (reg >= ADC_IDATAR1 && reg <= ADC_IDATAR4)
        return c->adc.injected[(reg - ADC_IDATAR1) / 4];
    switch (reg) {
    case ADC_STATR:
        return c->adc.statr;
    case ADC_CTLR1:
        return c->adc.ctlr1;
    case ADC_CTLR2:
        return c->adc.ctlr2;
    case ADC_SAMPTR1:
        return c->adc.samptr1;
    case ADC_SAMPTR2:
        return c->adc.samptr2;
    case ADC_WDHTR:
        return c->adc.high;
    case ADC_WDLTR:
        return c->adc.low;
    case ADC_ISQR:
        return c->adc.isqr;
    case ADC_RDATAR:
        c->adc.statr &= ~EOC;
        c->adc.request = false;
        adc_irqs(c);
        return c->adc.data;
    case ADC_DLYR:
        return c->adc.dlyr;
    }
    no_register(p, "the ADC", reg);
    return 0;
}

static void adc_work(nh_part *p, chip *c, int what, uint32_t clocks) {
    check_adc_clock(p, c);
    uint32_t clock = adc_divider(c->cfgr0);
    bool early = what == CALIBRATES && c->cycle < c->adc.on_since + 2 * clock;
    if (early)
        nh_fault(p, "the ADC is calibrated less than two of its clocks after ADON (RM 9.2.2)");
    uint32_t calvol = c->adc.ctlr1 >> 25 & 3; /* RM 9.3.2, CALVOL: only 01b and 10b are valid */
    bool aimless = what == CALIBRATES && (calvol == 0 || calvol == 3);
    if (aimless)
        nh_fault(p, "the ADC is calibrated with an invalid CALVOL in ADC_CTLR1 (RM 9.3.2)");
    if (c->adc.doing != RESTS)
        nh_fault(p, "the ADC is calibrated while it is busy; what comes of that is not documented");
    if (early || aimless || c->adc.doing != RESTS) {
        c->adc.ctlr2 &= ~(CAL | RSTCAL);
        return;
    }
    c->adc.doing = (uint8_t)what;
    wait_for(c, WAIT_ADC, c->cycle + clocks * clock);
}

static void write_ctlr2(nh_part *p, chip *c, uint32_t value) {
    uint32_t old = c->adc.ctlr2;
    c->adc.ctlr2 = (value & 0x001ef90f) | (old & (CAL | RSTCAL));
    if (!(value & ADON)) {
        c->adc.ctlr2 &= ~(CAL | RSTCAL);
        adc_halt(c);
        supply_current(p, c);
        return;
    }
    if (!(old & ADON)) {
        c->adc.on_since = c->cycle;
        c->adc.stable = c->now + ADC_STABLE;
        supply_current(p, c);
    }
    if (value & ~old & RSTCAL)
        adc_work(p, c, FORGETS, FORGETTING);
    else if (value & ~old & CAL)
        adc_work(p, c, CALIBRATES, CALIBRATION);
    else if ((old & ADON) && c->adc.ctlr2 == old && !(value & ADC_STARTS))
        adc_start(p, c, REGULAR); /* RM 9.3.3, ADON */
    if (value & SWSTART)
        adc_trigger(p, c, REGULAR, BY_SOFTWARE);
    if (value & JSWSTART)
        adc_trigger(p, c, INJECTED, BY_SOFTWARE);
    /* The timers have to know whether anyone listens to them. */
    timer_plan(c, 0);
    timer_plan(c, 1);
}

/* RM 9.3.4: the sampling time must not change while a sample is taken. */
static void write_samptr(nh_part *p, chip *c, uint32_t *samptr, uint32_t value) {
    if (value != *samptr && c->adc.doing <= INJECTED && !c->adc.sampled)
        nh_fault(p, "ADC_SAMPTR changes while the ADC takes a sample (RM 9.3.4)");
    *samptr = value;
}

static void adc_write(nh_part *p, chip *c, uint32_t reg, uint32_t value) {
    if (reg >= ADC_IOFR1 && reg <= ADC_IOFR4) {
        c->adc.offset[(reg - ADC_IOFR1) / 4] = value & 0x3ff;
        return;
    }
    if (reg >= ADC_RSQR1 && reg <= ADC_RSQR3) {
        c->adc.rsqr[(reg - ADC_RSQR1) / 4] = value & (reg == ADC_RSQR1 ? 0x00ffffff : 0x3fffffff);
        sequence_changes(p, c, REGULAR);
        return;
    }
    switch (reg) {
    case ADC_STATR: /* writing 0 clears */
        c->adc.statr &= value;
        break;
    case ADC_CTLR1:
        c->adc.ctlr1 = value & 0x06c0ffff;
        break;
    case ADC_CTLR2:
        write_ctlr2(p, c, value);
        break;
    case ADC_SAMPTR1:
        write_samptr(p, c, &c->adc.samptr1, value & 0x3ffff);
        break;
    case ADC_SAMPTR2:
        write_samptr(p, c, &c->adc.samptr2, value & 0x3fffffff);
        break;
    case ADC_WDHTR:
        c->adc.high = value & 0x3ff;
        break;
    case ADC_WDLTR:
        c->adc.low = value & 0x3ff;
        break;
    case ADC_ISQR:
        c->adc.isqr = value & 0x3fffff;
        sequence_changes(p, c, INJECTED);
        break;
    case ADC_DLYR:
        c->adc.dlyr = value & (DLYSRC | DLYVLU);
        break;
    default:
        no_register(p, "the ADC", reg);
    }
    adc_irqs(c);
}
