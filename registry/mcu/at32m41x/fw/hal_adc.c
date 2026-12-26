/* hal_adc.c - hal_adc_read() and hal_supply_mv() for an AT32M41x. RM is the reference manual, V2.02, DS the datasheet,
 * V2.03. */
#include <stm32.h>

/* RM table 18-1 */
int adc_channel(uint32_t adc, hal_pin pin) {
    static const struct {
        hal_pin pin;
        uint8_t channel, by; /* 1 for ADC1, 2 for ADC2 */
    } inputs[] = {
        {HAL_PA0, 0, 3},   {HAL_PA1, 1, 2},   {HAL_PA2, 2, 3},   {HAL_PA3, 3, 2},  {HAL_PA4, 4, 3},   {HAL_PA5, 5, 2},
        {HAL_PA6, 6, 3},   {HAL_PA7, 7, 2},   {HAL_PB0, 8, 2},   {HAL_PB1, 9, 3},  {HAL_PB2, 10, 2},  {HAL_PB11, 11, 3},
        {HAL_PB12, 12, 3}, {HAL_PB14, 14, 3}, {HAL_PB15, 15, 1}, {HAL_PF9, 23, 1}, {HAL_PF10, 24, 1}, {HAL_PF12, 26, 1},
    };
    for (uint32_t i = 0; i < COUNT(inputs); i++)
        if (inputs[i].pin == pin)
            return inputs[i].by & (adc == ADC1 ? 1 : 2) ? inputs[i].channel : -1;
    return -1;
}

#define VINTRV 17

/* RM 18.6.4, 18.6.5 and 18.6.16: channels 10 to 19 in the first of these registers, 0 to 9, and the rest */
void adc_sampling(uint32_t adc, uint32_t channel, uint32_t code) {
    static const uint8_t at[] = {0x10, 0x0c, 0x50};
    uint32_t shift = 3 * (channel % 10);
    io_change(adc + at[channel / 10], 7u << shift, code << shift);
}

void adc_on(void) {
    static const uint32_t all[] = {ADC1, ADC2};
    if (io_get(RCC_APB2ENR) & BIT(8))
        return;
    clocks_on(RCC_APB2ENR, ADC_CLOCKS);
    io_put(ADC_CCTRL, ITSRVEN | (ADC_DIVIDER - 2) << 16);
    for (uint32_t i = 0; i < COUNT(all); i++) {
        for (uint32_t channel = 0; channel < 28; channel++)
            adc_sampling(all[i], channel, SAMPLE_41);
        io_put(ADC_CTRL1(all[i]), SQEN);
        io_put(ADC_CTRL2(all[i]), ADCEN);
        /* RM 18.4.2.1: only once it is ready */
        if (!turns(ADC_STS(all[i]), RDY, RDY, 100))
            io_give_up();
        io_set(ADC_CTRL2(all[i]), ADCALINIT);
        if (!turns(ADC_CTRL2(all[i]), ADCALINIT, 0, 100))
            io_give_up();
        io_set(ADC_CTRL2(all[i]), ADCAL);
        if (!turns(ADC_CTRL2(all[i]), ADCAL, 0, 100))
            io_give_up();
    }
    adc_sampling(ADC1, VINTRV, SAMPLE_239); /* DS table 46 wants 5.1 us, this is 8 */
}

/* One conversion, 0..4095 */
static uint32_t convert(uint32_t adc, uint32_t channel) {
    io_put(ADC_OSQ3(adc), channel);
    io_put(ADC_STS(adc), ~OCCE); /* the other bits stay when written 1 */
    io_set(ADC_CTRL2(adc), OCSWTRG);
    if (!turns(ADC_STS(adc), OCCE, OCCE, 10000))
        io_give_up();
    return io_get(ADC_ODT(adc));
}

uint16_t hal_adc_read(hal_adc in) {
    adc_on();
    hal_pin_mode(in.pin, HAL_ANALOG);
    uint32_t adc = adc_channel(ADC1, in.pin) < 0 ? ADC2 : ADC1;
    return (uint16_t)(convert(adc, (uint32_t)adc_channel(adc, in.pin)) * 65535 / 4095);
}

/* Nobody measured the reference of each chip as ST does: 1.2 V, 3.3 % more or less (DS table 46). */
uint32_t hal_supply_mv(void) {
    adc_on();
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++)
        sum += convert(ADC1, VINTRV);
    return (1200u * 16 * 4095 + sum / 2) / sum;
}
