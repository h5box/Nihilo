/* hal_adc.c - hal_adc_read() and hal_supply_mv() for the STM32G4. RM is RM0440 Rev 8, DS the
 * datasheet of the STM32G431, DS12589 Rev 6. */
#include "stm32.h"

/* DS table 12: channels of ADC1 and ADC2. The STM32G474 has the same ones on these pins. */
static const struct {
    hal_pin pin;
    uint8_t channel[2];
} inputs[] = {
    {HAL_PA0, {1, 1}},  {HAL_PA1, {2, 2}},    {HAL_PA2, {3, 0}},   {HAL_PA3, {4, 0}},  {HAL_PA4, {0, 17}},
    {HAL_PA5, {0, 13}}, {HAL_PA6, {0, 3}},    {HAL_PA7, {0, 4}},   {HAL_PB0, {15, 0}}, {HAL_PB1, {12, 0}},
    {HAL_PB2, {0, 12}}, {HAL_PB11, {14, 14}}, {HAL_PB12, {11, 0}}, {HAL_PB14, {5, 0}}, {HAL_PB15, {0, 15}},
    {HAL_PC0, {6, 6}},  {HAL_PC1, {7, 7}},    {HAL_PC2, {8, 8}},   {HAL_PC3, {9, 9}},  {HAL_PC4, {0, 5}},
    {HAL_PC5, {0, 11}}, {HAL_PF0, {10, 0}},   {HAL_PF1, {0, 10}},
};

uint32_t adc_channel(uint32_t adc, hal_pin pin) {
    for (uint32_t i = 0; i < sizeof inputs / sizeof inputs[0]; i++)
        if (inputs[i].pin == pin)
            return inputs[i].channel[adc == ADC2];
    return 0;
}

#ifdef STM32G474
/* Pins that ADC1 and ADC2 do not reach: DS12288 Rev 6 table 12 */
static const struct {
    hal_pin pin;
    uint8_t channel;
    uint32_t adc;
} others[] = {{HAL_PB13, 5, ADC3}, {HAL_PA8, 1, ADC5}, {HAL_PA9, 2, ADC5}};
#endif

#define ADCAL BIT(31)
#define ADVREGEN BIT(28)
#define VREFEN BIT(22)
#define VREFINT 18

void adc_sampling(uint32_t adc, uint32_t channel, uint32_t code) {
    uint32_t shift = 3 * (channel % 10);
    io_change(ADC_SMPR(adc, channel), 7u << shift, code << shift);
}

/* RM 21.4.6 to 21.4.9: two converters that share a clock */
static void switch_on(uint32_t enable, uint32_t ccr, const uint32_t both[2]) {
    /* DS table 60: two at a time bear 42 MHz while the supply goes away or comes, below 2.7 V. A quarter of
     * 170 MHz is too much, so they take a sixth of SYSCLK, 28.3 MHz. */
    if (ccr == ADC12_CCR)
        io_change(RCC_CCIPR, 3u << 28, 2u << 28);
    else
        io_change(RCC_CCIPR, 3u << 30, 2u << 30);
    io_set(RCC_AHB2ENR, enable);
    io_get(RCC_AHB2ENR);
    io_put(ccr, 3u << 18 | VREFEN);
    for (int i = 0; i < 2; i++) {
        io_put(ADC_CR(both[i]), 0); /* out of DEEPPWD */
        io_put(ADC_CR(both[i]), ADVREGEN);
    }
    hal_delay_us(21); /* DS table 66: 20 us */
    for (int i = 0; i < 2; i++) {
        uint32_t adc = both[i];
        io_put(ADC_CR(adc), ADVREGEN | ADCAL);
        if (!turns(ADC_CR(adc), ADCAL, 0, 1000))
            io_give_up();
        hal_delay_us(1); /* RM 21.4.8: 4 cycles of the converter between ADCAL and ADEN */
        io_put(ADC_ISR(adc), ADRDY);
        io_put(ADC_CR(adc), ADVREGEN | ADEN);
        if (!turns(ADC_ISR(adc), ADRDY, ADRDY, 1000))
            io_give_up();
        for (uint32_t channel = 1; channel <= 18; channel++)
            adc_sampling(adc, channel, SAMPLE_47_5);
    }
}

void adc_on(void) {
    static const uint32_t both[2] = {ADC1, ADC2};
    if (io_get(RCC_AHB2ENR) & BIT(13))
        return;
    switch_on(BIT(13), ADC12_CCR, both);
    adc_sampling(ADC1, VREFINT, SAMPLE_247_5); /* DS table 24 wants 4 us, this is 8.7 */
}

/* One conversion, 0..4095. Those in step with a motor may come in between. */
enum { NOTHING = 4096 }; /* the motor has broken off every attempt for a millisecond */
static uint32_t convert_once(uint32_t adc, uint32_t channel) {
    io_put(ADC_SQR1(adc), channel << 6);
    io_put(ADC_ISR(adc), EOC);
    io_put(ADC_CR(adc), ADVREGEN | ADSTART); /* the other bits do nothing when written 0 */
    if (!turns(ADC_ISR(adc), EOC, EOC, 1000)) {
        io_put(ADC_CR(adc), ADVREGEN | ADSTP);
        if (!turns(ADC_CR(adc), ADSTART, 0, 1000))
            io_give_up();
        return NOTHING;
    }
    return io_get(ADC_DR(adc));
}

/* DS table 60: at least 1000 conversions a second, so the first after a pause does not count. */
static uint32_t convert(uint32_t adc, uint32_t channel) {
    static uint32_t used[8]; /* the millisecond after each converter's last conversion, 0 for none yet */
    uint32_t *last = &used[adc >> 8 & 7], now = hal_millis() + 1;
    if (*last != now && convert_once(adc, channel) == NOTHING)
        return NOTHING;
    *last = now;
    return convert_once(adc, channel);
}

/* hal_motor_init() takes no frequency that leaves no time for it. */
static uint16_t reading(uint32_t adc, uint32_t channel) {
    uint32_t value = convert(adc, channel);
    if (value == NOTHING)
        io_give_up();
    return (uint16_t)(value * 65535 / 4095);
}

uint16_t hal_adc_read(hal_adc in) {
#ifdef STM32G474
    for (uint32_t i = 0; i < COUNT(others); i++)
        if (others[i].pin == in.pin) {
            static const uint32_t both[2] = {ADC3, ADC5};
            if (!(io_get(RCC_AHB2ENR) & BIT(14)))
                switch_on(BIT(14), ADC345_CCR, both);
            hal_pin_mode(in.pin, HAL_ANALOG);
            return reading(others[i].adc, others[i].channel);
        }
#endif
    uint32_t adc = adc_channel(ADC1, in.pin) ? ADC1 : ADC2;
    adc_on();
    hal_pin_mode(in.pin, HAL_ANALOG);
    return reading(adc, adc_channel(adc, in.pin));
}

/* The maker measured the reference at 3.0 V, DS table 24. */
#define VREFINT_CAL 0x1fff75aau

/* The voltage of VREF+, against which hal_adc_read() measures; it is the supply where the two are joined. */
uint32_t hal_supply_mv(void) {
    adc_on();
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++) {
        uint32_t one = convert(ADC1, VREFINT);
        if (one == NOTHING)
            return 0;
        sum += one;
    }
    return (3000 * 16 * io_get16(VREFINT_CAL) + sum / 2) / sum;
}
