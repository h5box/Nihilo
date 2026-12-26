/* adc.c - the converter (DS 12.4): four pins and the temperature sensor. Its noise and its errors are left
 * out; it samples at the start of a conversion and gives the code of the ideal one. */

enum {
    ADC_CS = 0x00,
    ADC_RESULT = 0x04,
    ADC_FCS = 0x08,
    ADC_FIFO = 0x0c,
    ADC_DIV = 0x10,
    ADC_INTR = 0x14,
    ADC_INTE = 0x18,
    ADC_INTF = 0x1c,
    ADC_INTS = 0x20,
};
/* ADC_CS */
#define CS_EN BIT(0)
#define CS_TS_EN BIT(1)
#define CS_START_ONCE BIT(2)
#define CS_START_MANY BIT(3)
#define CS_READY BIT(8)
#define CS_BITS 0x1fff00bu
/* ADC_FCS */
#define FCS_EN BIT(0)
#define FCS_SHIFT BIT(1)
#define FCS_DREQ BIT(3)
#define FCS_UNDER BIT(10)
#define FCS_OVER BIT(11)
#define FCS_BITS 0x0f00000fu
/* DS 12.4.3.2: cycles of clk_adc for one conversion */
#define ADC_CYCLES 96

/* On this pad an input comes in, or the supply that all are compared with. */
static int adc_pin(const chip *c, uint32_t channel) {
    static const uint8_t pads[4] = {26, 27, 28, 29};
    return channel < SENSOR ? c->pin_of[pads[channel]] : PIN_ADC_AVDD;
}

static double adc_volts(nh_part *p, const chip *c, uint32_t channel) {
    if (channel < SENSOR)
        return nh_volts(p, adc_pin(c, channel));
    /* DS 12.4.6. The chip is taken to be as warm as the air. */
    return c->adc.cs & CS_TS_EN ? 0.706 - 1.721e-3 * (nh_ambient(p) - 27) : 0;
}

static uint32_t adc_code(nh_part *p, const chip *c, uint32_t channel) {
    double code = adc_volts(p, c, channel) / nh_volts(p, PIN_ADC_AVDD) * 4096;
    uint32_t told = code < 0 ? 0 : code > 4095 ? 4095 : (uint32_t)code;
    nh_converted(p, adc_pin(c, channel), told);
    return told;
}

static uint32_t adc_threshold(const adc *a) {
    return a->fcs >> 24 & 15;
}

static void adc_tell(nh_part *p, chip *c) {
    const adc *a = &c->adc;
    bool full = a->filled >= adc_threshold(a) && a->filled;
    irq_line(p, c, IRQ_ADC_FIFO, (full && a->inte) || a->intf);
}

static nh_time adc_time(const chip *c, uint64_t cycles) {
    return cycles * c->clk.period[CLK_ADC] / 1000;
}

static void adc_begin(nh_part *p, chip *c) {
    adc *a = &c->adc;
    a->channel = a->cs >> 12 & 15;
    if (a->channel > SENSOR) {
        nh_fault(p, "AINSEL in ADC_CS is %u; this package has the channels 0 to 4", (unsigned)a->channel);
        a->channel = SENSOR;
    }
    a->busy = true;
    a->pending = false;
    a->result_next = (uint16_t)adc_code(p, c, a->channel);
    wait_time(c, WAIT_ADC, c->now + adc_time(c, ADC_CYCLES));
}

/* DS 12.4.3.3: with DIV below the time of a conversion one follows the other. The fractions of the period
 * add up. */
static void adc_pace(chip *c) {
    adc *a = &c->adc;
    uint32_t period = 256 + (a->div & 0xffffff);
    if (!(a->cs & CS_START_MANY) || !(a->cs & CS_EN) || !c->clk.period[CLK_ADC] || period <= 256 * ADC_CYCLES) {
        wait_time(c, WAIT_ADC_PACE, NH_NEVER);
        return;
    }
    a->part += period;
    wait_time(c, WAIT_ADC_PACE, c->now + adc_time(c, a->part >> 8));
    a->part &= 255;
}

static void adc_pace_due(nh_part *p, chip *c, int n) {
    (void)n;
    adc_pace(c);
    if (c->adc.busy)
        c->adc.pending = true;
    else
        adc_begin(p, c);
}

static void adc_due(nh_part *p, chip *c, int n) {
    (void)n;
    adc *a = &c->adc;
    a->busy = false;
    a->result = a->result_next;
    if (a->fcs & FCS_EN) {
        if (a->filled == ADC_DEEP)
            a->fcs |= FCS_OVER;
        else
            a->fifo[(a->first + a->filled++) % ADC_DEEP] = (uint16_t)(a->fcs & FCS_SHIFT ? a->result >> 4 : a->result);
    }
    /* DS 12.4.3.4: round robin goes on to the next channel whose bit is set. */
    uint32_t round = a->cs >> 16 & 0x1ff;
    if (round) {
        uint32_t next = a->cs >> 12 & 15;
        do
            next = (next + 1) % 9;
        while (!(round >> next & 1));
        a->cs = (a->cs & ~(15u << 12)) | next << 12;
    }
    adc_tell(p, c);
    if ((a->cs & CS_EN) && (a->cs & CS_START_MANY) && (a->pending || c->due[WAIT_ADC_PACE] == NEVER))
        adc_begin(p, c);
}

static void adc_reset(nh_part *p, chip *c, int n) {
    (void)n;
    memset(&c->adc, 0, sizeof c->adc);
    wait_time(c, WAIT_ADC, NH_NEVER);
    wait_time(c, WAIT_ADC_PACE, NH_NEVER);
    adc_tell(p, c);
}

static void adc_clock(nh_part *p, chip *c, int n) {
    (void)n;
    if (!c->adc.busy || c->clk.period[CLK_ADC])
        return;
    nh_fault(p, "clk_adc stops during a conversion");
    c->adc.busy = false;
    wait_time(c, WAIT_ADC, NH_NEVER);
}

static uint32_t adc_read(nh_part *p, chip *c, int n, uint32_t reg) {
    (void)n;
    adc *a = &c->adc;
    if (reg == ADC_FIFO) {
        if (!a->filled) {
            a->fcs |= FCS_UNDER;
            return 0;
        }
        uint32_t word = a->fifo[a->first];
        a->first = (uint8_t)((a->first + 1) % ADC_DEEP);
        a->filled--;
        adc_tell(p, c);
        return word;
    }
    stays(p, c, NEVER);
    bool full = a->filled && a->filled >= adc_threshold(a);
    switch (reg) {
    case ADC_CS: /* DS 12.4.3: ready some cycles after EN; here at once */
        return a->cs | ((a->cs & CS_EN) && !a->busy ? CS_READY : 0);
    case ADC_RESULT:
        return a->result;
    case ADC_FCS:
        return a->fcs | (a->filled ? 0 : BIT(8)) | (a->filled == ADC_DEEP ? BIT(9) : 0) | (uint32_t)a->filled << 16;
    case ADC_DIV:
        return a->div;
    case ADC_INTR:
        return full;
    case ADC_INTE:
        return a->inte;
    case ADC_INTF:
        return a->intf;
    case ADC_INTS:
        return (full && a->inte) || a->intf;
    }
    return no_register(p, "ADC", reg);
}

static void adc_control(nh_part *p, chip *c, uint32_t value) {
    adc *a = &c->adc;
    uint32_t was = a->cs;
    bool start = value & CS_START_ONCE;
    a->cs = value & CS_BITS;
    double hertz = hertz_of(c->clk.period[CLK_ADC]);
    if ((start || (value & CS_START_MANY)) && !(value & CS_EN))
        nh_fault(p, "a conversion is started while the converter is switched off (EN in ADC_CS)");
    if ((a->cs & CS_EN) && (hertz < 47.5e6 || hertz > 48.5e6))
        nh_fault(p, "the converter is switched on with a clk_adc of %g MHz; it has to be 48 MHz (DS table 573)",
                 hertz / 1e6);
    if ((value >> 16 & 0x1e0))
        nh_fault(p, "RROBIN in ADC_CS has channels that this package does not have: 0 to 4 are there");
    if (!(a->cs & CS_EN) || !hertz) {
        a->busy = a->pending = false;
        wait_time(c, WAIT_ADC, NH_NEVER);
        wait_time(c, WAIT_ADC_PACE, NH_NEVER);
        return;
    }
    if ((a->cs & ~was & CS_START_MANY) || ((a->cs & ~was & CS_EN) && (a->cs & CS_START_MANY))) {
        a->part = 0;
        adc_pace(c);
        start = true;
    }
    if (start && !a->busy)
        adc_begin(p, c);
}

static void adc_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, how how) {
    (void)n;
    adc *a = &c->adc;
    switch (reg) {
    case ADC_CS:
        adc_control(p, c, put(a->cs, value, how));
        break;
    case ADC_FCS: {
        uint32_t flags = a->fcs & (FCS_UNDER | FCS_OVER) & ~value;
        a->fcs = (put(a->fcs, value, how) & FCS_BITS) | flags;
        break;
    }
    case ADC_DIV:
        a->div = put(a->div, value, how) & 0xffffff;
        a->part = 0;
        if (a->cs & CS_START_MANY)
            adc_pace(c);
        break;
    case ADC_INTE:
        a->inte = put(a->inte, value, how) & 1;
        break;
    case ADC_INTF:
        a->intf = put(a->intf, value, how) & 1;
        break;
    case ADC_RESULT:
    case ADC_FIFO:
    case ADC_INTR:
    case ADC_INTS:
        return;
    default:
        no_register(p, "ADC", reg);
        return;
    }
    adc_tell(p, c);
}

static const block_kind adc_kind = {.read = adc_read, .write = adc_write, .reset = adc_reset, .clock = adc_clock};
