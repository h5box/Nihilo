/* dac.c - the two converters to analog, at PA4 and PA5 (RM chapter 14). Each is a source behind a switch
 * in the package, which the converter sets and closes. VREF+ is VDDA in this package. */

enum {
    DAC_CR = 0x00,
    DAC_SWTRIGR = 0x04,
    DAC_DHR12R1 = 0x08, /* 12R 12L 8R of channel 1, of channel 2, of both */
    DAC_DHR8RD = 0x28,
    DAC_DOR1 = 0x2c,
    DAC_DOR2 = 0x30,
    DAC_SR = 0x34,
};
/* CR, each channel in a half of its own */
#define DAC_EN BIT(0)
#define DAC_BOFF BIT(1)
#define DAC_TEN BIT(2)
#define DAC_TSEL(half) ((half) >> 3 & 7)
#define DAC_WAVE (3u << 6)
#define DAC_DMAEN BIT(12)
#define DAC_DMAUDRIE BIT(13)
#define DAC_DMAUDR BIT(13) /* in SR */

/* DS table 74: the resistance without the buffer, at the most; tWAKEUP, typical; how near to its supplies the
 * buffer comes */
#define DAC_BARE_OHMS 15e3
#define DAC_WAKES (6500 * NH_NS)
#define DAC_MARGIN 0.2
/* No document says it for the buffer. This one loses 1 % with the heaviest load allowed, 5 kOhm; an estimate. */
#define DAC_BUFFER_OHMS 50.0

typedef struct dac_pin {
    uint8_t pad, volts, ohms, on, request;
} dac_pin;
static const dac_pin dac_pins[DAC_CHANNELS] = {
    {PA4, ELEM_DAC1_VOLTS, ELEM_DAC1_OHMS, ELEM_DAC1_ON_CLOSED, REQ_DAC1},
    {PA5, ELEM_DAC2_VOLTS, ELEM_DAC2_OHMS, ELEM_DAC2_ON_CLOSED, REQ_DAC2},
};

/* Table 76: the number of the timer whose TRGO each TSEL takes */
enum { DAC_BY_EXTI9 = 6, DAC_BY_SOFTWARE = 7 };
static const uint8_t dac_timers[8] = {6, 8, 7, 5, 2, 4};

static uint32_t dac_half(uint32_t word, int k) {
    return word >> 16 * k & 0xffff;
}

/* Brings the source behind the pin in line. */
static void dac_shows(nh_part *p, chip *c, int k) {
    const dac_pin *at = &dac_pins[k];
    uint32_t cr = dac_half(c->dac.cr, k);
    bool on = cr & DAC_EN && c->now >= c->dac.ready[k];
    if (on) {
        double top = nh_volts(p, PIN_VDDA), volts = top * c->dac.dor[k] / 4096;
        if (!(cr & DAC_BOFF))
            volts = volts < DAC_MARGIN ? DAC_MARGIN : volts > top - DAC_MARGIN ? top - DAC_MARGIN : volts;
        nh_tune(p, at->volts, volts);
        nh_tune(p, at->ohms, cr & DAC_BOFF ? DAC_BARE_OHMS : DAC_BUFFER_OHMS);
    }
    if (on != c->dac_shown[k])
        nh_tune(p, at->on, on);
    c->dac_shown[k] = on;
}

/* The channel is awake. */
static void dac_due(nh_part *p, chip *c, int k) {
    dac_shows(p, c, k);
}

/* Without a supply nothing is behind the pins. */
static void dac_power_off(nh_part *p, chip *c) {
    for (int k = 0; k < DAC_CHANNELS; k++)
        if (c->dac_shown[k]) {
            nh_tune(p, dac_pins[k].on, 0);
            c->dac_shown[k] = false;
        }
}

static void dac_irq(nh_part *p, chip *c) {
    bool asks = false;
    for (int k = 0; k < DAC_CHANNELS; k++)
        asks |= c->dac.late[k] && dac_half(c->dac.cr, k) & DAC_DMAUDRIE;
    irq_share(p, c, IRQ_TIM6_DAC, 16, asks); /* the timers have the numbers below */
}

/* The data go on into DOR, RM 14.3.4; the one to three clocks that this takes are left out. */
static void dac_loads(nh_part *p, chip *c, int k) {
    if (c->dac.dor[k] == c->dac.dhr[k])
        return;
    c->dac.dor[k] = c->dac.dhr[k];
    dac_shows(p, c, k);
}

static void dac_triggers(nh_part *p, chip *c, int k) {
    dac *d = &c->dac;
    int request = dac_pins[k].request;
    dac_loads(p, c, k);
    if (!(dac_half(d->cr, k) & DAC_DMAEN) || d->late[k])
        return;
    /* RM 14.3.7: the last request has not been served, and no more of them are made. */
    if (c->dma.pulses[request >> 5] & BIT(request & 31)) {
        d->late[k] = true;
        dma_forget(c, request);
        dac_irq(p, c);
    } else {
        dma_pulse(p, c, request);
    }
}

/* Whether a channel takes this trigger */
static bool dac_awaits(const chip *c, int k, uint32_t select) {
    uint32_t cr = dac_half(c->dac.cr, k);
    return cr & DAC_EN && cr & DAC_TEN && DAC_TSEL(cr) == select;
}

static bool dac_follows(const chip *c, int k, int timer) {
    uint32_t select = DAC_TSEL(dac_half(c->dac.cr, k));
    return dac_timers[select] == timer + 1 && dac_awaits(c, k, select);
}

static void dac_hears(nh_part *p, chip *c, int timer, int what, uint32_t edges) {
    if (what != TELLS_TRGO || !(edges & RISES))
        return;
    for (int k = 0; k < DAC_CHANNELS; k++)
        if (dac_follows(c, k, timer))
            dac_triggers(p, c, k);
}

static uint32_t dac_listens(const chip *c, int timer) {
    for (int k = 0; k < DAC_CHANNELS; k++)
        if (dac_follows(c, k, timer))
            return BIT(TELLS_TRGO);
    return 0;
}

static void dac_line(nh_part *p, chip *c, int line) {
    for (int k = 0; line == 9 && k < DAC_CHANNELS; k++)
        if (dac_awaits(c, k, DAC_BY_EXTI9))
            dac_triggers(p, c, k);
}

/* --------------------------------------------------------------- registers */

static void dac_reset(nh_part *p, chip *c, int n) {
    (void)n;
    memset(&c->dac, 0, sizeof c->dac);
    for (int k = 0; k < DAC_CHANNELS; k++) {
        wait_time(c, WAIT_DAC1 + k, NEVER);
        dac_shows(p, c, k);
    }
    dac_irq(p, c);
}

/* The registers for data: which channels one is for, and how its 12 bits lie; 8 bits are the upper part. */
static bool dac_has(uint32_t reg, int k) {
    uint32_t group = (reg - DAC_DHR12R1) / 12;
    return group == 2 || group == (uint32_t)k;
}
static int dac_place(uint32_t reg, int k) {
    uint32_t kind = (reg - DAC_DHR12R1) / 4;
    return kind < 6 ? 0 : kind == 8 ? 8 * k : 16 * k;
}

static uint32_t dac_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    const dac *d = &c->dac;
    uint32_t value = 0;
    uint32_t word = reg & ~3u;
    if (word >= DAC_DHR12R1 && word <= DAC_DHR8RD) {
        uint32_t form = (word - DAC_DHR12R1) / 4 % 3;
        for (int k = 0; k < DAC_CHANNELS; k++) {
            uint32_t own = form == 0 ? d->dhr[k] : form == 1 ? d->dhr[k] << 4 : d->dhr[k] >> 4;
            value |= dac_has(word, k) ? own << dac_place(word, k) : 0;
        }
    } else if (word == DAC_CR) {
        value = d->cr;
    } else if (word == DAC_DOR1 || word == DAC_DOR2) {
        value = d->dor[word == DAC_DOR2];
    } else if (word == DAC_SR) {
        value = (d->late[0] ? DAC_DMAUDR : 0) | (d->late[1] ? DAC_DMAUDR << 16 : 0);
    } else if (word != DAC_SWTRIGR) { /* its bits are cleared a cycle later */
        no_register(p, "DAC", reg);
    }
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void dac_control(nh_part *p, chip *c, uint32_t value) {
    dac *d = &c->dac;
    uint32_t old = d->cr;
    d->cr = value & 0x3fff3fff;
    for (int k = 0; k < DAC_CHANNELS; k++) {
        uint32_t was = dac_half(old, k), is = dac_half(d->cr, k);
        /* 14.5.1: only used with a trigger */
        if (is & DAC_WAVE && is & DAC_TEN && is & DAC_EN)
            refuse(p, "noise and triangles of the DAC (WAVE in DAC_CR)");
        if (was & is & DAC_EN && DAC_TSEL(was) != DAC_TSEL(is))
            nh_fault(p, "TSEL%d of the DAC is changed while the channel is on (RM 14.3.6)", k + 1);
        if (is & ~was & DAC_EN) {
            if (pad_mode(c, dac_pins[k].pad) != MODE_ANALOG)
                nh_fault(p, "the DAC puts a voltage out at " PAD_FORMAT ", which is not set up as an analog pin",
                         PAD_NAME(dac_pins[k].pad));
            d->ready[k] = c->now + DAC_WAKES;
            wait_time(c, WAIT_DAC1 + k, d->ready[k]);
        }
        if (was & ~is & DAC_DMAEN)
            dma_forget(c, dac_pins[k].request);
        if ((was ^ is) & (DAC_EN | DAC_BOFF))
            dac_shows(p, c, k);
        /* 14.3.4: without a trigger the data go on by themselves. */
        if (!(is & DAC_TEN))
            dac_loads(p, c, k);
    }
    dac_irq(p, c);
    adc_listens_anew(p, c);
}

static void dac_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    dac *d = &c->dac;
    /* 14.5 asks for words, but the DMA of ST's own examples writes less; RM 2.1 says what the bridge makes of it. */
    if (bytes != 4) {
        value *= bytes == 2 ? 0x00010001u : 0x01010101u;
        reg &= ~3u;
    }
    if (reg >= DAC_DHR12R1 && reg <= DAC_DHR8RD) {
        uint32_t form = (reg - DAC_DHR12R1) / 4 % 3;
        for (int k = 0; k < DAC_CHANNELS; k++) {
            if (!dac_has(reg, k))
                continue;
            uint32_t own = value >> dac_place(reg, k);
            d->dhr[k] = (uint16_t)(form == 0 ? own & 0xfff : form == 1 ? own >> 4 & 0xfff : (own & 0xff) << 4);
            if (!(dac_half(d->cr, k) & DAC_TEN))
                dac_loads(p, c, k);
        }
    } else if (reg == DAC_CR) {
        dac_control(p, c, value);
    } else if (reg == DAC_SWTRIGR) {
        /* 14.3.7: software asks for no DMA. */
        for (int k = 0; k < DAC_CHANNELS; k++)
            if (value >> k & 1 && dac_awaits(c, k, DAC_BY_SOFTWARE))
                dac_loads(p, c, k);
    } else if (reg == DAC_SR) {
        for (int k = 0; k < DAC_CHANNELS; k++)
            if (dac_half(value, k) & DAC_DMAUDR)
                d->late[k] = false;
        dac_irq(p, c);
    } else if (reg != DAC_DOR1 && reg != DAC_DOR2) { /* these can only be read */
        no_register(p, "DAC", reg);
    }
}

static const block_kind dac_kind = {.read = dac_read, .write = dac_write, .reset = dac_reset};
