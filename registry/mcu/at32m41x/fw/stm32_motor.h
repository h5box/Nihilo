/* stm32_motor.h - what hal_motor.c, which the STM32F4 lends, has to know of an AT32M41x: its two converters and its
 * four amplifiers. RM is the reference manual, V2.02, DS the datasheet, V2.03. */
#ifndef STM32_MOTOR_H
#define STM32_MOTOR_H

#define MOTOR_TIMER HAL_TMR1
#define MOTOR_TRIGGER 1u /* RM table 18-2: TMR1_TRGOUT */
#define ADC_IRQHandler ADC1_2_IRQHandler

/* DS table 8; PA14 is left to the debugger. An input has to stay for 8 cycles, 44 ns (RM 14.6.4.18). */
#define BRK TIM_BKE | 3u << 16, TIM_BKP, TIM_BIF
#define BRK2 BIT(24) | 3u << 20, BIT(25), BIT(8)
static const trip_input trips[] = {
    {HAL_SIGNAL(PA6, TMR1_BRK), BRK},    {HAL_SIGNAL(PA15, TMR1_BRK), BRK},   {HAL_SIGNAL(PB8, TMR1_BRK), BRK},
    {HAL_SIGNAL(PB10, TMR1_BRK), BRK},   {HAL_SIGNAL(PB12, TMR1_BRK), BRK},   {HAL_SIGNAL(PC13, TMR1_BRK), BRK},
    {HAL_SIGNAL(PA11, TMR1_BRK2), BRK2}, {HAL_SIGNAL(PC14, TMR1_BRK2), BRK2},
};

static const uint32_t converter[] = {ADC1, ADC2};
#define ADC_SR(adc) ADC_STS(adc)
#define JEOC BIT(2)
#define ADC_CR1(adc) ADC_CTRL1(adc)
#define JEOCIE BIT(7)
#define SCAN SQEN
#define ADC_CR2(adc) ADC_CTRL2(adc)
#define ADC_JDR(adc, rank) ((adc) + 0x38 + 4 * (rank)) /* from 1 */

/* Of what is behind a pin, DS table 44 allows 3.4 kohm for a current and 7.9 for the others. */
#define SAMPLE_CURRENT SAMPLE_13
#define SAMPLE_INPUT SAMPLE_28
/* 13.5 and 28.5 cycles, and 12.5 for the bits (RM 18.4.2.3) */
#define ADC_CURRENT_CYCLES (26 * ADC_DIVIDER)
#define ADC_INPUT_CYCLES (41 * ADC_DIVIDER)
/* DS table 42, tlatr, and one of the bus */
#define ADC_LATENCY_CYCLES (3 * ADC_DIVIDER)

/* RM table 21-1: the pins that each amplifier can hear, by INPSSEL. The outputs of all four reach ADC1, those of the
 * first two ADC2 as well (RM table 18-1). */
enum { AMPLIFIERS = 4, AMP_INPUTS = 3, AMP_CHANNEL = 19, FOR_ADC2 = 2 };
static const hal_pin amp_pins[AMPLIFIERS][AMP_INPUTS] = {
    {HAL_PA1, HAL_PA3, HAL_PA7},
    {HAL_PA7, HAL_PB14, HAL_PB0},
    {HAL_PB0, HAL_PB13, HAL_PA1},
    {HAL_PB13, HAL_NO_PIN, HAL_PB11},
};
/* The pins of their outputs, where a comparator hears them */
static const hal_pin amp_out[AMPLIFIERS] = {HAL_PA2, HAL_PA6, HAL_PB1, HAL_PB12};
#define OP_CTRL(i) (0x40013b00u + 4 * (i))
#define OPEN BIT(0)
#define USERTRIM BIT(4)
#define OP_SET (2u << 5 | BIT(7)) /* its own gain, high speed */
#define OP_INSIDE BIT(8)          /* output to the converters, and not to a pin */
#define CALEN BIT(11)
#define CALSEL(pair) ((pair) ? 3u << 12 : 1u << 12)
#define TRIM(pair, value) ((value) << ((pair) ? 24 : 19))

/* RM table 20-3: which comparator hears a pin at its other input than that for a threshold, by which NINVSEL */
static const struct {
    hal_pin pin;
    uint8_t comparator, select;
} comparators[] = {
    {HAL_PA5, 0, 0}, {HAL_PA1, 0, 1}, {HAL_PA0, 0, 2}, {HAL_PB1, 0, 3},
    {HAL_PA7, 1, 0}, {HAL_PA3, 1, 1}, {HAL_PA2, 1, 2},
};
#define CMP_CTRLSTS(i) (0x40013830u + 0x10 * (i))
#define CMPEN BIT(0)
#define CMPVALUE BIT(30)
#define DAC_CTRL 0x40007400u
#define DAC_DTH(i) (0x40007408u + 4 * (i))
#define TIM_AF1(tim) ((tim) + 0x60)

/* INPSSEL at which an amplifier hears a pin; AMP_INPUTS: at none */
static uint32_t amp_input(uint32_t amplifier, hal_pin pin) {
    uint32_t i = 0;
    while (i < AMP_INPUTS && amp_pins[amplifier][i] != pin)
        i++;
    return i;
}

static bool watched(const wiring *w, uint32_t i) {
    return w->over >> i & 1;
}

/* Whether an amplifier gives input i to the converters without a pin */
static bool inside(const wiring *w, uint32_t i) {
    return w->gain && i < w->currents && !watched(w, i);
}

/* Where else converters and comparators find it: at its own pin, or at that of an amplifier which is watched */
static hal_pin found_at(const wiring *w, uint32_t i) {
    return w->gain && i < w->currents ? amp_out[w->amp[i]] : w->pins[i];
}

static uint32_t comparator_at(hal_pin pin) {
    uint32_t i = 0;
    while (i < COUNT(comparators) && comparators[i].pin != pin)
        i++;
    return i;
}

/* Whether a comparator of its own hears each current that is watched, and no amplifier drives a pin of others */
static bool watchable(const wiring *w) {
    uint32_t used = 0;
    for (uint32_t i = 0; w->over >> i; i++) {
        if (!watched(w, i))
            continue;
        hal_pin at = found_at(w, i);
        uint32_t k = comparator_at(at);
        if (k == COUNT(comparators) || used & BIT(comparators[k].comparator))
            return false;
        used |= BIT(comparators[k].comparator);
        for (uint32_t n = 0; w->gain && n < w->count; n++)
            if (w->pins[n] == at)
                return false;
        for (uint32_t n = 0; w->gain && n < OTHERS; n++)
            if (w->others[n] == at)
                return false;
    }
    return true;
}

static bool reaches(const wiring *w, uint32_t i, uint32_t k) {
    return inside(w, i) ? !k || w->amp[i] < FOR_ADC2 : adc_channel(converter[k], found_at(w, i)) >= 0;
}

/* Gives each current an amplifier of its own, one of which at least ADC2 can hear. */
static bool amplify(wiring *w) {
    for (uint32_t choice = 0; choice < AMPLIFIERS * AMPLIFIERS * AMPLIFIERS; choice++) {
        uint32_t used = 0, i = 0;
        bool second = false;
        for (; i < w->currents; i++) {
            uint32_t amp = choice >> 2 * i & 3;
            if (used & BIT(amp) || amp_input(amp, w->pins[i]) == AMP_INPUTS)
                break;
            used |= BIT(amp);
            w->amp[i] = (uint8_t)amp;
            second |= reaches(w, i, 1);
        }
        if (i == w->currents && second && watchable(w))
            return true;
    }
    return false;
}

/* Of the currents two at a time are converted, of all at most four by one. Among the ways that these pins allow, the
 * one that is ready first: bit i gives input i to ADC2. */
static bool plan(wiring *w) {
    uint32_t best = UINT32_MAX;
    if (w->gain & (w->gain - 1) || w->gain > 64 || (w->gain ? !amplify(w) : !watchable(w)))
        return false;
    for (uint32_t way = 0; way < BIT(w->count); way++) {
        uint32_t ranks[2] = {0, 0}, time[2] = {0, 0}, i = 0;
        for (; i < w->count; i++) {
            uint32_t k = way >> i & 1;
            if (!reaches(w, i, k) || ++ranks[k] > (i < w->currents ? (w->currents + 1) / 2 : 4))
                break;
            time[k] += i < w->currents ? ADC_CURRENT_CYCLES : ADC_INPUT_CYCLES;
        }
        uint32_t last = time[1] > time[0];
        if (i < w->count || time[last] >= best)
            continue;
        best = w->cycles = time[last];
        w->last = converter[last];
        for (i = 0; i < w->count; i++)
            w->by[i] = way >> i & 1;
    }
    return best != UINT32_MAX;
}

static uint32_t channel_of(const wiring *w, uint32_t i) {
    return inside(w, i) ? AMP_CHANNEL + w->amp[i] : (uint32_t)adc_channel(converter[w->by[i]], found_at(w, i));
}

/* RM 21.4: the amplifier compares a voltage with itself and gives nearly the whole supply until its trimming value is
 * large enough; each value takes a millisecond, by a clock that may be 2 % too fast. All amplifiers at a time, halving
 * what is left: 5 steps for each of the two pairs of transistors. */
static void calibrate(const wiring *w, uint32_t *trims) {
    for (uint32_t pair = 0; pair < 2; pair++) {
        uint32_t found[3] = {0, 0, 0};
        for (uint32_t bit = 16; bit; bit /= 2) {
            for (uint32_t i = 0; i < w->currents; i++)
                io_put(OP_CTRL(w->amp[i]), OP_SET | OP_INSIDE | OPEN | USERTRIM | CALEN | CALSEL(pair) |
                                               TRIM(pair, found[i] + bit - 1) | trims[i]);
            hal_delay_us(1050);
            for (uint32_t i = 0; i < w->currents; i++)
                if (adc_convert(ADC1, AMP_CHANNEL + w->amp[i]) > 2048)
                    found[i] += bit;
        }
        for (uint32_t i = 0; i < w->currents; i++)
            trims[i] |= TRIM(pair, found[i]);
    }
}

/* RM 21.6.1: the feedback inside gives 2 << code. DS table 50: an amplifier wakes up within 3 us. */
static void amplifiers_on(const wiring *w) {
    uint32_t code = 0, trims[3] = {0, 0, 0};
    while (2u << code < w->gain)
        code++;
    clocks_on(RCC_APB2ENR, BIT(14)); /* that of SCFG */
    calibrate(w, trims);
    for (uint32_t i = 0; i < w->currents; i++) {
        if (watched(w, i)) {
            hal_pin_mode(w->pins[i], HAL_ANALOG);
            hal_pin_mode(found_at(w, i), HAL_ANALOG);
        }
        io_put(OP_CTRL(w->amp[i]), OP_SET | (watched(w, i) ? 0 : OP_INSIDE) | OPEN | USERTRIM | trims[i] | code << 14 |
                                       amp_input(w->amp[i], w->pins[i]) << 2);
    }
    hal_delay_us(4);
}

/* Each comparator has a converter to analog of its own, of 6 bits; the threshold is rounded up. */
static bool watch(const wiring *w, float volts, uint32_t *watching) {
    /* DS table 50: an amplifier ends 0.1 V below its supply, two steps of the converter. */
    float supply = (float)hal_supply_mv(), highest = w->gain ? 61 : 63;
    clocks_on(RCC_APB2ENR, BIT(14)); /* that of SCFG, which has the comparators */
    clocks_on(RCC_APB1ENR, BIT(29));
    for (uint32_t i = 0; w->over >> i; i++) {
        if (!watched(w, i))
            continue;
        hal_pin at = found_at(w, i);
        uint32_t sum = 0, k = comparator_at(at), own = comparators[k].comparator;
        for (int n = 0; n < 16; n++)
            sum += hal_adc_read((hal_adc){.pin = at});
        float rise = 1000 * volts * (float)(w->gain ? w->gain : 1) / supply;
        float steps = 64 * ((float)sum / (16 * 65535.0f) + rise);
        if (!(steps < highest))
            return false;
        io_put(DAC_DTH(own), (uint32_t)steps + 1);
        io_set(DAC_CTRL, BIT(16 * own));
        io_put(CMP_CTRLSTS(own), CMPEN | (2 + own) << 4 | (uint32_t)comparators[k].select << 8);
        *watching |= BIT(own);
    }
    hal_delay_us(12); /* DS table 48: a converter to analog takes 10 us, table 49: a comparator starts within 1 */
    return true;
}

/* They are active high, so a trip input that is not is turned round. The filter of both waits for 24 cycles, 0.13 us: a
 * transistor that switches makes a spike in its shunt. */
static uint32_t also_breaks(uint32_t tim, uint32_t watching, uint32_t protect) {
    io_put(TIM_AF1(tim), watching << 1 | (protect & TIM_BKE ? BIT(0) | (protect & TIM_BKP ? 0 : BIT(9)) : 0));
    return (protect & ~(15u << 16)) | TIM_BKE | TIM_BKP | 6u << 16;
}

static bool over_now(uint32_t watching) {
    bool over = false;
    for (uint32_t i = 0; watching >> i; i++)
        over |= watching >> i & 1 && io_get(CMP_CTRLSTS(i)) & CMPVALUE;
    return over;
}

#endif
