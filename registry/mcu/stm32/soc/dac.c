/* dac.c - the converters to analog (RM chapter 22): DAC1 and, in category 3, DAC2 with outputs at pins, and
 * DAC3 and DAC4 for what is inside.
 *
 * Behind a pin stands a source with a resistance, in the circuit of the device. A new value is there at
 * once, although the real one takes 1.7 us to settle (DS table 68), and is a part of VREF+ as it is
 * at that moment. */

enum {
    DAC_CR = 0x00,
    DAC_SWTRGR = 0x04,
    DAC_DHR12R1 = 0x08,
    DAC_DHR12RD = 0x20,
    DAC_DHR12LD = 0x24,
    DAC_DHR8RD = 0x28,
    DAC_DOR1 = 0x2c,
    DAC_DOR2 = 0x30,
    DAC_SR = 0x34,
    DAC_CCR = 0x38,
    DAC_MCR = 0x3c,
    DAC_SHSR1 = 0x40,
    DAC_SHSR2 = 0x44,
    DAC_SHHR = 0x48,
    DAC_SHRR = 0x4c,
    DAC_STR1 = 0x58,
    DAC_STR2 = 0x5c,
    DAC_STMODR = 0x60,
};
/* DAC_CR, for the first channel; the second is 16 bits on, as in the others. */
#define DAC_EN BIT(0)
#define DAC_TEN BIT(1)
#define DAC_TSEL(cr) ((cr) >> 2 & 15)
#define DAC_WAVE (3u << 6)
#define DAC_DMAEN BIT(12)
#define DAC_DMAUDRIE BIT(13)
#define DAC_CEN BIT(14)
/* DAC_SR */
#define DAC_RDY BIT(11)
#define DAC_DMAUDR BIT(13)
/* DAC_MCR */
#define DAC_MODE 7u
#define DAC_DOUBLE BIT(8)
#define DAC_SINFORMAT BIT(9)
#define DAC_HFSEL(mcr) ((mcr) >> 14 & 3)
#define DAC_MCR_BITS 0x0307c307u

/* DS table 68: resistance without the buffer, times until a channel is ready with it and without,
 * and how near the buffer comes to its supplies. */
#define DAC_BARE_OHMS 11.7e3
#define DAC_READY (4200 * NH_NS)
#define DAC_READY_BARE (2000 * NH_NS)
#define DAC_READY_INSIDE (1400 * NH_NS) /* DS table 70, DAC3 and DAC4 */
#define DAC_MARGIN 0.2
/* No document says it for the buffer. This one loses 1 % with the heaviest load allowed, 5 kOhm; an estimate. */
#define DAC_BUFFER_OHMS 50.0

/* Those with pins; `volts` is ELEM_.._VOLTS, `on` the switch behind it. */
typedef struct dac_pin {
    uint8_t pad, volts, ohms, on;
} dac_pin;
#define DAC_PIN(pad, name)                                                                                             \
    { pad, ELEM_##name##_VOLTS, ELEM_##name##_OHMS, ELEM_##name##_ON_CLOSED }
static const dac_pin dac_pins[] = {
    DAC_PIN(PA4, DAC1),
    DAC_PIN(PA5, DAC2),
#ifdef CHIP_IS_BIG
    DAC_PIN(PA6, DAC3),
#endif
};

typedef struct dac_traits {
    const char *name;
    int8_t pins; /* the first in the list above, or -1 */
    uint8_t channels, irq, requests[2];
} dac_traits;
/* In the order of their numbers in the lists of blocks. RM 22.3, table 14 and table 97 (DMAMUX) */
static const dac_traits dac_has[DACS] = {
    {"DAC1", 0, 2, IRQ_TIM6_DAC, {DMA_DAC1_CH1, DMA_DAC1_CH2}},
    {"DAC3", -1, 2, IRQ_TIM6_DAC, {DMA_DAC3_CH1, DMA_DAC3_CH2}},
#ifdef CHIP_IS_BIG
    {"DAC2", 2, 1, IRQ_TIM7, {DMA_DAC2_CH1, 0}},
    {"DAC4", -1, 2, IRQ_TIM7, {DMA_DAC4_CH1, DMA_DAC4_CH2}},
#endif
};

/* RM tables 186 to 189, by TSEL. From 9 on they come from HRTIM1. */
enum { DAC_BY_SOFTWARE, DAC_BY_EXTI9 = 6, DAC_BY_HRTIM = 9 };
static int dac_timer(int n, uint32_t select) {
    static const uint8_t timers[DAC_BY_HRTIM] = {
        [1] = B_TIM8, [2] = B_TIM7, [3] = B_TIM15, [4] = B_TIM2, [5] = B_TIM4, [7] = B_TIM6, [8] = B_TIM3};
    if (select == DAC_BY_SOFTWARE || select == DAC_BY_EXTI9 || select >= DAC_BY_HRTIM)
        return -1;
    return select == 1 && n == 1 ? B_TIM1 : timers[select];
}

static uint32_t dac_half(uint32_t word, int k) {
    return word >> 16 * k & 0xffff;
}

static bool dac_buffered(const chip *c, int n, int k) {
    return dac_has[n].pins >= 0 && (dac_half(c->dac[n].mcr, k) & 2) == 0;
}

/* Volts of a channel that is on, as comparators and amplifiers see them too, else 0 */
static double dac_volts(nh_part *p, const chip *c, int n, int k) {
    if (!(dac_half(c->dac[n].cr, k) & DAC_EN))
        return 0;
    double top = nh_volts(p, PIN_VREF), volts = top * c->dac[n].dor[k] / 4096;
    if (!dac_buffered(c, n, k))
        return volts;
    top = nh_volts(p, PIN_VDDA) < top ? nh_volts(p, PIN_VDDA) : top;
    return volts < DAC_MARGIN ? DAC_MARGIN : volts > top - DAC_MARGIN ? top - DAC_MARGIN : volts;
}

/* opamp.c: one may hear a converter. */
static void opamp_moved(nh_part *p, chip *c);

/* Brings the source behind the pin in line. */
static void dac_shows(nh_part *p, chip *c, int n, int k) {
    opamp_moved(p, c);
    if (dac_has[n].pins < 0)
        return;
    const dac_pin *at = &dac_pins[dac_has[n].pins + k];
    uint32_t mode = dac_half(c->dac[n].mcr, k) & DAC_MODE;
    bool on = dac_half(c->dac[n].cr, k) & DAC_EN && mode != 3;
    if (on && pad_mode(c, at->pad) != MODE_ANALOG)
        nh_fault(p, "%s puts a voltage out at " PAD_FORMAT ", which is not set up as an analog pin", dac_has[n].name,
                 PAD_NAME(at->pad));
    if (on) {
        nh_tune(p, at->volts, dac_volts(p, c, n, k));
        nh_tune(p, at->ohms, dac_buffered(c, n, k) ? DAC_BUFFER_OHMS : DAC_BARE_OHMS);
    }
    if (on != c->dac_shown[n][k])
        nh_tune(p, at->on, on);
    c->dac_shown[n][k] = on;
}

/* Without a supply nothing is behind the pins. */
static void dac_power_off(nh_part *p, chip *c) {
    for (int n = 0; n < DACS; n++)
        for (int k = 0; k < 2; k++)
            if (c->dac_shown[n][k]) {
                nh_tune(p, dac_pins[dac_has[n].pins + k].on, 0);
                c->dac_shown[n][k] = false;
            }
}

static void dac_irq(nh_part *p, chip *c, int n) {
    const dac *d = &c->dac[n];
    bool asks = d->late[0] && d->cr & DAC_DMAUDRIE;
    asks |= d->late[1] && d->cr >> 16 & DAC_DMAUDRIE;
    irq_share(p, c, dac_has[n].irq, 16 + n, asks);
}

/* A new value, RM 22.4.5. The first bit of a signed one is turned round (RM 22.4.4). */
static void dac_loads(nh_part *p, chip *c, int n, int k) {
    dac *d = &c->dac[n];
    uint32_t cr = dac_half(d->cr, k);
    if (cr & DAC_EN && c->now < d->ready[k])
        nh_fault(p, "%s gets a value or a trigger before channel %d is ready, see DAC%dRDY in DAC_SR (RM 22.4.3)",
                 dac_has[n].name, k + 1, k + 1);
    double mhz = hclk(c) / 1e6;
    if (cr & DAC_EN && DAC_HFSEL(d->mcr) < (mhz > 161 ? 2u : mhz > 81 ? 1u : 0u))
        nh_fault(p, "%s is too fast for HFSEL in DAC_MCR at %.0f MHz (RM table 191)", dac_has[n].name, mhz);
    uint32_t code = d->dhr[k] ^ (dac_half(d->mcr, k) & DAC_SINFORMAT ? 0x800 : 0);
    if (d->dor[k] == code)
        return;
    d->dor[k] = (uint16_t)code;
    dac_shows(p, c, n, k);
    comp_moved(p, c);
}

static void dac_triggers(nh_part *p, chip *c, int n, int k, bool software) {
    dac *d = &c->dac[n];
    dac_loads(p, c, n, k);
    int request = dac_has[n].requests[k];
    if (software || !(dac_half(d->cr, k) & DAC_DMAEN))
        return;
    /* RM 22.4.8: the last request has not been served. */
    if (c->dma.pulses[request >> 5] & BIT(request & 31)) {
        d->late[k] = true;
        dac_irq(p, c, n);
    } else {
        dma_pulse(p, c, request);
    }
}

static bool dac_awaits(const chip *c, int n, int k, uint32_t *select) {
    uint32_t cr = dac_half(c->dac[n].cr, k);
    *select = DAC_TSEL(cr);
    return cr & DAC_EN && cr & DAC_TEN;
}

static void dac_hears(nh_part *p, chip *c, int timer, int what, uint32_t edges) {
    uint32_t select;
    if (what != TELLS_TRGO || !(edges & RISES))
        return;
    for (int n = 0; n < DACS; n++)
        for (int k = 0; k < 2; k++)
            if (dac_awaits(c, n, k, &select) && dac_timer(n, select) == traits[timer].block)
                dac_triggers(p, c, n, k, false);
}

static uint32_t dac_listens(const chip *c, int timer) {
    uint32_t select;
    for (int n = 0; n < DACS; n++)
        for (int k = 0; k < 2; k++)
            if (dac_awaits(c, n, k, &select) && dac_timer(n, select) == traits[timer].block)
                return BIT(TELLS_TRGO);
    return 0;
}

static void dac_line(nh_part *p, chip *c, int line) {
    uint32_t select;
    for (int n = 0; line == 9 && n < DACS; n++)
        for (int k = 0; k < 2; k++)
            if (dac_awaits(c, n, k, &select) && select == DAC_BY_EXTI9)
                dac_triggers(p, c, n, k, false);
}

/* --------------------------------------------------------------- registers */

static void dac_reset(nh_part *p, chip *c, int n) {
    memset(&c->dac[n], 0, sizeof c->dac[n]);
    c->dac[n].idle[2] = c->dac[n].idle[3] = 0x00010001; /* SHHR and SHRR */
    for (int k = 0; k < dac_has[n].channels; k++)
        dac_shows(p, c, n, k);
    dac_irq(p, c, n);
}

/* The registers for data: which channels one writes, and where the 12 bits of each begin; a 8-bit value
 * is the upper part of them. DAC_DHR12R1, 12L1 and 8R1, the same for the second, then for both. */
static uint32_t dac_data(const dac *d, uint32_t reg) {
    uint32_t kind = (reg - DAC_DHR12R1) / 4, form = kind % 3;
    uint32_t word = 0;
    for (int k = 0; k < 2; k++) {
        if (kind < 6 && k != (int)(kind / 3))
            continue;
        uint32_t value = form == 0 ? d->dhr[k] : form == 1 ? d->dhr[k] << 4 : d->dhr[k] >> 4;
        word |= value << (kind < 6 ? 0 : form == 2 ? 8 * k : 16 * k);
    }
    return word;
}

/* What stands in the registers of the functions that are left out, after a reset: RM 22.7.17 to 22.7.23 */
/* Registers of sample and hold and of the sawtooth. They act only with bit 2 of MODEx and with WAVEx = 11b, which are
 * refused; ST's library writes some of them for every channel. RM 22.7.17 to 22.7.23 */
static const uint32_t dac_idle_bits[DAC_IDLE] = {0x3ff,      0x3ff,      0x03ff03ff, 0x00ff00ff,
                                                 0xffff1fff, 0xffff3fff, 0x0f0f0f0f};
static int dac_idle(uint32_t reg) {
    static const uint8_t at[DAC_IDLE] = {DAC_SHSR1, DAC_SHSR2, DAC_SHHR, DAC_SHRR, DAC_STR1, DAC_STR2, DAC_STMODR};
    int i = 0;
    while (at[i] != reg)
        i++;
    return i;
}

static uint32_t dac_read(nh_part *p, chip *c, int n, uint32_t reg, int bytes) {
    const dac *d = &c->dac[n];
    uint32_t value = 0, word = reg & ~3u;
    if (word >= DAC_DHR12R1 && word <= DAC_DHR8RD) {
        value = dac_data(d, word);
    } else {
        switch (word) {
        case DAC_CR:
            value = d->cr;
            break;
        case DAC_SWTRGR: /* cleared a cycle later */
            break;
        case DAC_DOR1:
        case DAC_DOR2:
            value = d->dor[word == DAC_DOR2];
            break;
        case DAC_SR:
            for (int k = 0; k < 2; k++) {
                bool ready = dac_half(d->cr, k) & DAC_EN && c->now >= d->ready[k];
                value |= ((ready ? DAC_RDY : 0) | (d->late[k] ? DAC_DMAUDR : 0)) << 16 * k;
            }
            break;
        case DAC_MCR:
            value = d->mcr;
            break;
        case DAC_CCR:
            refuse(p, "the trimming of the DAC's buffer (DAC_CCR)");
            break;
        case DAC_SHSR1:
        case DAC_SHSR2:
        case DAC_SHHR:
        case DAC_SHRR:
        case DAC_STR1:
        case DAC_STR2:
        case DAC_STMODR:
            value = d->idle[dac_idle(word)];
            break;
        default:
            no_register(p, dac_has[n].name, reg);
        }
    }
    return value >> 8 * (reg & 3) & lanes(bytes);
}

static void dac_control(nh_part *p, chip *c, int n, uint32_t value) {
    dac *d = &c->dac[n];
    uint32_t old = d->cr;
    if (dac_has[n].channels < 2)
        value &= 0xffff;
    if (value & (DAC_CEN | DAC_CEN << 16)) {
        refuse(p, "calibrating the DAC (CEN in DAC_CR)");
        value &= ~(DAC_CEN | DAC_CEN << 16);
    }
    if (value & (DAC_WAVE | DAC_WAVE << 16)) {
        refuse(p, "noise, triangles and sawteeth of the DAC (WAVE in DAC_CR)");
        value &= ~(DAC_WAVE | DAC_WAVE << 16);
    }
    d->cr = value & 0x7fff7fff;
    for (int k = 0; k < dac_has[n].channels; k++) {
        uint32_t was = dac_half(old, k), is = dac_half(d->cr, k);
        if (is & DAC_TEN && DAC_TSEL(is) >= DAC_BY_HRTIM)
            refuse(p, "a trigger from HRTIM1 for the DAC (TSEL in DAC_CR)");
        if (was & is & DAC_EN && DAC_TSEL(was) != DAC_TSEL(is))
            nh_fault(p, "TSEL of %s is changed while the channel is on (RM 22.4.7)", dac_has[n].name);
        if (is & ~was & DAC_EN)
            d->ready[k] = c->now + (dac_has[n].pins < 0     ? DAC_READY_INSIDE
                                    : dac_buffered(c, n, k) ? DAC_READY
                                                            : DAC_READY_BARE);
        if (was & ~is & DAC_DMAEN)
            dma_forget(c, dac_has[n].requests[k]);
        if ((was ^ is) & DAC_EN)
            dac_shows(p, c, n, k);
    }
    dac_irq(p, c, n);
    comp_moved(p, c);
    for (int i = 0; i < TIMERS; i++) /* they have to know that somebody listens now */
        if (c->tim[i].clocked) {
            timer_sync(p, c, i);
            timer_plan(p, c, i);
        }
}

static void dac_write(nh_part *p, chip *c, int n, uint32_t reg, uint32_t value, int bytes) {
    dac *d = &c->dac[n];
    if (bytes != 4) {
        nh_fault(p, "%s is written by %d bytes, but only takes words (RM 22.7)", dac_has[n].name, bytes);
        return;
    }
    if (reg >= DAC_DHR12R1 && reg <= DAC_DHR8RD) {
        uint32_t kind = (reg - DAC_DHR12R1) / 4, form = kind % 3;
        for (int k = 0; k < dac_has[n].channels; k++) {
            if (kind < 6 && k != (int)(kind / 3))
                continue;
            uint32_t own = value >> (kind < 6 ? 0 : form == 2 ? 8 * k : 16 * k);
            d->dhr[k] = (uint16_t)(form == 0 ? own & 0xfff : form == 1 ? own >> 4 & 0xfff : (own & 0xff) << 4);
            if (!(dac_half(d->cr, k) & DAC_TEN))
                dac_loads(p, c, n, k);
        }
        return;
    }
    switch (reg) {
    case DAC_CR:
        dac_control(p, c, n, value);
        break;
    case DAC_SWTRGR:
        if (value & ~3u)
            refuse(p, "noise, triangles and sawteeth of the DAC (WAVE in DAC_CR)");
        for (int k = 0; k < dac_has[n].channels; k++) {
            uint32_t cr = dac_half(d->cr, k);
            if (value >> k & 1 && cr & DAC_TEN && DAC_TSEL(cr) == DAC_BY_SOFTWARE)
                dac_triggers(p, c, n, k, true);
        }
        break;
    case DAC_SR:
        for (int k = 0; k < 2; k++)
            if (dac_half(value, k) & DAC_DMAUDR)
                d->late[k] = false;
        dac_irq(p, c, n);
        break;
    case DAC_MCR:
        for (int k = 0; k < 2; k++) {
            if (dac_half(value, k) & 4)
                refuse(p, "sample and hold, and the sawtooth of the DAC");
            if (dac_half(value, k) & DAC_DOUBLE)
                refuse(p, "two values of the DAC in one transfer (DMADOUBLE in DAC_MCR)");
            /* RM 22.7.16: the mode stays while the channel is on. */
            if (dac_half(d->cr, k) & DAC_EN)
                value = (value & ~(DAC_MODE << 16 * k)) | (d->mcr & DAC_MODE << 16 * k);
        }
        d->mcr = value & DAC_MCR_BITS & ~(4u | 4u << 16 | DAC_DOUBLE | DAC_DOUBLE << 16);
        break;
    case DAC_DOR1: /* read only */
    case DAC_DOR2:
        break;
    case DAC_CCR:
        refuse(p, "the trimming of the DAC's buffer (DAC_CCR)");
        break;
    case DAC_SHSR1:
    case DAC_SHSR2:
    case DAC_SHHR:
    case DAC_SHRR:
    case DAC_STR1:
    case DAC_STR2:
    case DAC_STMODR:
        d->idle[dac_idle(reg)] = value & dac_idle_bits[dac_idle(reg)];
        break;
    default:
        no_register(p, dac_has[n].name, reg);
    }
}

static const block_kind dac_kind = {.read = dac_read, .write = dac_write, .reset = dac_reset};
