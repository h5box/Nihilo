/* hal_adc.c - hal_adc_read() and hal_supply_mv() for the STM32F4. RM is RM0090 Rev 23, DS the datasheet of
 * the STM32F405, DS8626 Rev 12. */
#include "stm32.h"

/* DS table 7: the channels of ADC1 and ADC2 are the same ones. ADC3 has some of them: those on ports A and C. */
int adc_channel(hal_pin pin) {
    if (pin <= HAL_PA7)
        return pin;
    if (pin == HAL_PB0 || pin == HAL_PB1)
        return 8 + pin - HAL_PB0;
    if (pin >= HAL_PC0 && pin <= HAL_PC5)
        return 10 + pin - HAL_PC0;
    return -1;
}

bool adc_reaches(uint32_t adc, hal_pin pin) {
    int channel = adc_channel(pin);
    return channel >= 0 && (adc != ADC3 || channel < 4 || (channel >= 10 && channel < 14));
}

#define VREFINT 17

void adc_sampling(uint32_t adc, uint32_t channel, uint32_t code) {
    uint32_t shift = 3 * (channel % 10);
    io_change(ADC_SMPR(adc, channel), 7u << shift, code << shift);
}

void adc_on(void) {
    static const uint32_t all[] = {ADC1, ADC2, ADC3};
    if (io_get(RCC_APB2ENR) & BIT(8))
        return;
    io_set(RCC_APB2ENR, 7 * BIT(8));
    io_get(RCC_APB2ENR);
    io_put(ADC_CCR, TSVREFE | 1u << 16); /* a quarter of the clock of the bus, 21 MHz */
    for (int i = 0; i < 3; i++) {
        for (uint32_t channel = 0; channel < 16; channel++)
            adc_sampling(all[i], channel, SAMPLE_28);
        io_put(ADC_CR1(all[i]), SCAN);
        io_put(ADC_CR2(all[i]), ADON);
    }
    adc_sampling(ADC1, VREFINT, SAMPLE_480); /* DS table 72 wants 10 us, this is 23 */
    hal_delay_us(10);                        /* DS tables 67 and 72: 3 for the converters, 10 for the reference */
}

/* One conversion, 0..4095. Those in step with a motor may come in between. */
static uint32_t convert(uint32_t adc, uint32_t channel) {
    io_put(ADC_SQR3(adc), channel);
    io_put(ADC_SR(adc), ~EOC); /* the other bits stay when written 1 */
    io_set(ADC_CR2(adc), SWSTART);
    if (!turns(ADC_SR(adc), EOC, EOC, 10000))
        io_give_up();
    return io_get(ADC_DR(adc));
}

uint16_t hal_adc_read(hal_adc in) {
    adc_on();
    hal_pin_mode(in.pin, HAL_ANALOG);
    return (uint16_t)(convert(ADC1, (uint32_t)adc_channel(in.pin)) * 65535 / 4095);
}

/* The maker measured the reference at 3.3 V, DS table 73. */
#define VREFINT_CAL 0x1fff7a2au

uint32_t hal_supply_mv(void) {
    adc_on();
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++)
        sum += convert(ADC1, VREFINT);
    return (3300 * 16 * io_get16(VREFINT_CAL) + sum / 2) / sum;
}
