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
#define OP_CTRL(i) (0x40013b00u + 4 * (i))
#define OPEN BIT(0)
#define USERTRIM BIT(4)
#define OP_SET (2u << 5 | BIT(7) | BIT(8)) /* its own gain, high speed, output to the converters */
#define CALEN BIT(11)
#define CALSEL(pair) ((pair) ? 3u << 12 : 1u << 12)
#define TRIM(pair, value) ((value) << ((pair) ? 24 : 19))

/* INPSSEL at which an amplifier hears a pin; AMP_INPUTS: at none */
static uint32_t amp_input(uint32_t amplifier, hal_pin pin) {
    uint32_t i = 0;
    while (i < AMP_INPUTS && amp_pins[amplifier][i] != pin)
        i++;
    return i;
}

/* Gives each current an amplifier of its own, one of which at least ADC2 can hear. */
static bool amplify(wiring *w) {
    for (uint32_t choice = 0; choice < AMPLIFIERS * AMPLIFIERS * AMPLIFIERS; choice++) {
        uint32_t used = 0, i = 0;
        for (; i < w->currents; i++) {
            uint32_t amp = choice >> 2 * i & 3;
            if (used & BIT(amp) || amp_input(amp, w->pins[i]) == AMP_INPUTS)
                break;
            used |= BIT(amp);
            w->amp[i] = (uint8_t)amp;
        }
        if (i == w->currents && used & (BIT(FOR_ADC2) - 1))
            return true;
    }
    return false;
}

static bool reaches(const wiring *w, uint32_t i, uint32_t k) {
    if (w->gain && i < w->currents)
        return !k || w->amp[i] < FOR_ADC2;
    return adc_channel(converter[k], w->pins[i]) >= 0;
}

/* Of the currents two at a time are converted, of all at most four by one. Among the ways that these pins allow, the
 * one that is ready first: bit i gives input i to ADC2. */
static bool plan(wiring *w) {
    uint32_t best = UINT32_MAX;
    if (w->gain & (w->gain - 1) || w->gain > 64 || (w->gain && !amplify(w)))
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
    return w->gain && i < w->currents ? AMP_CHANNEL + w->amp[i]
                                      : (uint32_t)adc_channel(converter[w->by[i]], w->pins[i]);
}

/* RM 21.4: the amplifier compares a voltage with itself and gives nearly the whole supply until its trimming value is
 * large enough; each value takes a millisecond, by a clock that may be 2 % too fast. All amplifiers at a time, halving
 * what is left: 5 steps for each of the two pairs of transistors. */
static void calibrate(const wiring *w, uint32_t *trims) {
    for (uint32_t pair = 0; pair < 2; pair++) {
        uint32_t found[3] = {0, 0, 0};
        for (uint32_t bit = 16; bit; bit /= 2) {
            for (uint32_t i = 0; i < w->currents; i++)
                io_put(OP_CTRL(w->amp[i]),
                       OP_SET | OPEN | USERTRIM | CALEN | CALSEL(pair) | TRIM(pair, found[i] + bit - 1) | trims[i]);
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
    for (uint32_t i = 0; i < w->currents; i++)
        io_put(OP_CTRL(w->amp[i]),
               OP_SET | OPEN | USERTRIM | trims[i] | code << 14 | amp_input(w->amp[i], w->pins[i]) << 2);
    hal_delay_us(4);
}

#endif
