/* dac.c - the two converters to analog of 6 bits, for the comparators, the amplifiers and PA4 and PA5 (RM chapter 19,
 * DS table 48).
 *
 * A new value is there at once, where a real one takes 5 to 10 us. At a pin it stands behind 68 kohm, as the datasheet
 * has it: with a load it gives way. */

enum {
    DAC_CTRL = 0x00,
    DAC_SWTRG = 0x04,
    DAC_D1DTH = 0x08,
    DAC_D2DTH = 0x0c,
    DAC_DDDTH = 0x10,
    DAC_D1ODT = 0x14,
    DAC_D2ODT = 0x18,
    DAC_STS = 0x1c,
    DAC_OUTEN = 0x20,
};
/* CTRL, each of them in a half of its own */
#define DAC_EN BIT(0)
#define DAC_FROM_INTRV BIT(1)
#define DAC_TRGEN BIT(2)
#define DAC_TRGSEL(half) ((half) >> 3 & 7)
#define DAC_DMAEN BIT(12)
#define DAC_DMAUDRIEN BIT(13)
#define DAC_DMAUDRF BIT(13) /* in STS */
#define DAC_CTRL_BITS 0x303f303fu
#define DAC_WAKES (8 * NH_US)

static void comp_moved(nh_part *p, chip *c);
static void op_moved(nh_part *p, chip *c);
static void adc_listens_anew(nh_part *p, chip *c);

typedef struct dac_pin {
    uint8_t pad, volts, on, request;
} dac_pin;
/* RM 19.3 and table 9-3 */
static const dac_pin dac_pins[DAC_CHANNELS] = {
    {PA4, ELEM_DAC1_VOLTS, ELEM_DAC1_ON_CLOSED, 6},
    {PA5, ELEM_DAC2_VOLTS, ELEM_DAC2_ON_CLOSED, 41},
};

/* RM table 19-1: the block of the timer whose TRGOUT each DxTRGSEL takes */
enum { DAC_BY_EXINT9 = 6, DAC_BY_SOFTWARE = 7 };
static const uint8_t dac_timers[8] = {B_TMR6, B_TMR3, B_TMR7, B_TMR9, 0, B_TMR4};

static uint32_t dac_half(uint32_t word, int k) {
    return word >> 16 * k & 0xffff;
}

/* What the comparators and amplifiers get from number k */
static double dac_volts(nh_part *p, chip *c, int k) {
    uint32_t ctrl = dac_half(c->dac.ctrl, k);
    if (!(ctrl & DAC_EN))
        nh_fault(p, "DAC%d is used but not switched on (D%dEN in DAC_CTRL)", k + 1, k + 1);
    double whole = ctrl & DAC_FROM_INTRV ? nh_stimulus(p, STIM_REFERENCE) : nh_volts(p, PIN_VDDA);
    return ctrl & DAC_EN ? whole * c->dac.odt[k] / 64 : 0;
}

/* Brings the source behind the pin in line. */
static void dac_shows(nh_part *p, chip *c, int k) {
    bool on = dac_half(c->dac.ctrl, k) & DAC_EN && c->dac.outen >> k & 1 && c->now >= c->dac.ready[k];
    if (on)
        nh_tune(p, dac_pins[k].volts, dac_volts(p, c, k));
    if (on != c->dac_shown[k])
        nh_tune(p, dac_pins[k].on, on);
    c->dac_shown[k] = on;
}

static void dac_moved(nh_part *p, chip *c, int k) {
    dac_shows(p, c, k);
    comp_moved(p, c);
    op_moved(p, c);
}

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
        asks |= c->dac.late[k] && dac_half(c->dac.ctrl, k) & DAC_DMAUDRIEN;
    irq_share(p, c, IRQ_TMR6_DAC, 16, asks); /* the timers have the numbers below */
}

/* RM 19.4.1; the one to three clocks that this takes are left out. */
static void dac_loads(nh_part *p, chip *c, int k) {
    if (c->dac.odt[k] == c->dac.dth[k])
        return;
    c->dac.odt[k] = c->dac.dth[k];
    dac_moved(p, c, k);
}

static void dac_triggers(nh_part *p, chip *c, int k) {
    dac *d = &c->dac;
    int request = dac_pins[k].request;
    dac_loads(p, c, k);
    if (!(dac_half(d->ctrl, k) & DAC_DMAEN) || d->late[k])
        return;
    /* RM 19.3: the last request has not been served, and no more of them are made. */
    if (c->dma.pulses[request >> 5] & BIT(request & 31)) {
        d->late[k] = true;
        dma_forget(c, request);
        dac_irq(p, c);
    } else {
        dma_pulse(p, c, request);
    }
}

static bool dac_awaits(const chip *c, int k, uint32_t select) {
    uint32_t ctrl = dac_half(c->dac.ctrl, k);
    return ctrl & DAC_TRGEN && DAC_TRGSEL(ctrl) == select;
}

static bool dac_follows(const chip *c, int k, int timer) {
    uint32_t select = DAC_TRGSEL(dac_half(c->dac.ctrl, k));
    return select != 4 && select < DAC_BY_EXINT9 && dac_timers[select] == traits[timer].block &&
           dac_awaits(c, k, select);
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
        if (dac_awaits(c, k, DAC_BY_EXINT9))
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

static uint32_t dac_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    (void)n;
    const dac *d = &c->dac;
    uint32_t value = 0;
    switch (reg & ~3u) {
    case DAC_CTRL:
        value = d->ctrl;
        break;
    case DAC_SWTRG: /* its bits are cleared a cycle later */
        break;
    case DAC_D1DTH:
    case DAC_D2DTH:
        value = d->dth[(reg - DAC_D1DTH) / 4];
        break;
    case DAC_DDDTH:
        value = d->dth[0] | (uint32_t)d->dth[1] << 8;
        break;
    case DAC_D1ODT:
    case DAC_D2ODT:
        value = d->odt[(reg - DAC_D1ODT) / 4];
        break;
    case DAC_STS:
        value = (d->late[0] ? DAC_DMAUDRF : 0) | (d->late[1] ? DAC_DMAUDRF << 16 : 0);
        break;
    case DAC_OUTEN:
        value = d->outen;
        break;
    default:
        no_register(p, "DAC", reg);
    }
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void dac_control(nh_part *p, chip *c, uint32_t value) {
    dac *d = &c->dac;
    uint32_t old = d->ctrl;
    d->ctrl = value & DAC_CTRL_BITS;
    for (int k = 0; k < DAC_CHANNELS; k++) {
        uint32_t was = dac_half(old, k), is = dac_half(d->ctrl, k);
        if (is & DAC_TRGEN && DAC_TRGSEL(is) == 4)
            nh_fault(p, "D%dTRGSEL of the DAC is 4, which is reserved (RM table 19-1)", k + 1);
        if (is & ~was & DAC_EN) {
            d->ready[k] = c->now + DAC_WAKES;
            wait_time(c, WAIT_DAC1 + k, d->ready[k]);
        }
        if (was & ~is & DAC_DMAEN)
            dma_forget(c, dac_pins[k].request);
        if (!(is & DAC_TRGEN))
            dac_loads(p, c, k);
        if ((was ^ is) & (DAC_EN | DAC_FROM_INTRV))
            dac_moved(p, c, k);
    }
    dac_irq(p, c);
    adc_listens_anew(p, c);
}

static void dac_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    (void)n;
    dac *d = &c->dac;
    if (bytes != 4) {
        nh_fault(p, "the registers of the DAC take only accesses of 32 bits (RM 19.5)");
        return;
    }
    switch (reg) {
    case DAC_CTRL:
        dac_control(p, c, value);
        break;
    case DAC_SWTRG: /* software asks for no DMA */
        for (int k = 0; k < DAC_CHANNELS; k++)
            if (value >> k & 1 && dac_awaits(c, k, DAC_BY_SOFTWARE))
                dac_loads(p, c, k);
        break;
    case DAC_D1DTH:
    case DAC_D2DTH:
    case DAC_DDDTH:
        for (int k = 0; k < DAC_CHANNELS; k++) {
            if (reg != DAC_DDDTH && k != (int)(reg - DAC_D1DTH) / 4)
                continue;
            d->dth[k] = value >> (reg == DAC_DDDTH ? 8 * k : 0) & 63;
            if (!(dac_half(d->ctrl, k) & DAC_TRGEN))
                dac_loads(p, c, k);
        }
        break;
    case DAC_D1ODT: /* these can only be read */
    case DAC_D2ODT:
        break;
    case DAC_STS:
        for (int k = 0; k < DAC_CHANNELS; k++)
            if (dac_half(value, k) & DAC_DMAUDRF)
                d->late[k] = false;
        dac_irq(p, c);
        break;
    case DAC_OUTEN:
        d->outen = value & 3;
        for (int k = 0; k < DAC_CHANNELS; k++) {
            if (value >> k & 1 && pad_mode(c, dac_pins[k].pad) != MODE_ANALOG)
                nh_fault(p, "the DAC puts a voltage out at " PAD_FORMAT ", which is not set up as an analog pin",
                         PAD_NAME(dac_pins[k].pad));
            dac_shows(p, c, k);
        }
        break;
    default:
        no_register(p, "DAC", reg);
    }
}

static const block_kind dac_kind = {.read = dac_read, .write = dac_write, .reset = dac_reset};
