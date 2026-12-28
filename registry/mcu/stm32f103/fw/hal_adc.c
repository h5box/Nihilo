/* hal_adc.c - hal_adc_read() and hal_supply_mv() for the STM32F103 (RM chapter 11), with ADC1. RM is RM0008 Rev 9, DS
 * the datasheet DS5319 Rev 20. */
#include <stm32.h>

#define ADC1 0x40012400u
#define ADC_SR (ADC1 + 0x00)
#define EOC BIT(1)
#define ADC_CR2 (ADC1 + 0x08)
#define ADON BIT(0)
#define CAL BIT(2)
#define RSTCAL BIT(3)
#define BY_SOFTWARE (7u << 17 | BIT(20)) /* EXTSEL and EXTTRIG */
#define SWSTART BIT(22)
#define TSVREFE BIT(23)
#define ADC_SMPR1 (ADC1 + 0x0c)
#define ADC_SMPR2 (ADC1 + 0x10)
#define ADC_SQR3 (ADC1 + 0x34)
#define ADC_DR (ADC1 + 0x4c)

#define VREFINT 17
#define VREFINT_MV 1200 /* DS table 12: 1160 to 1240 up to 85 °C; the maker has not measured it for each chip */

/* Each of ten channels with this code, RM 11.12.4 */
#define ALL_WITH(code) ((code) * 01111111111u)
enum { SAMPLE_28 = 3, SAMPLE_239 = 7 }; /* and a half */

static void adc_on(void) {
    if (io_get(RCC_APB2ENR) & BIT(9))
        return;
    clocks_on(RCC_APB2ENR, BIT(9));
    io_put(ADC_SMPR2, ALL_WITH(SAMPLE_28));
    io_put(ADC_SMPR1, SAMPLE_239 << 3 * (VREFINT - 10)); /* DS table 12 wants 5.1 us, this is 20 */
    io_put(ADC_CR2, ADON | BY_SOFTWARE | TSVREFE);
    hal_delay_us(10); /* DS table 47, tSTAB: 1; and some for the reference, of which no table tells */
    io_set(ADC_CR2, RSTCAL);
    if (!turns(ADC_CR2, RSTCAL, 0, 1000))
        io_give_up();
    io_set(ADC_CR2, CAL);
    if (!turns(ADC_CR2, CAL, 0, 1000))
        io_give_up();
}

/* One conversion, 0..4095 */
static uint32_t convert(uint32_t channel) {
    io_put(ADC_SQR3, channel);
    io_put(ADC_SR, ~EOC); /* the other bits stay when written 1 */
    io_set(ADC_CR2, SWSTART);
    if (!turns(ADC_SR, EOC, EOC, 10000))
        io_give_up();
    return io_get(ADC_DR);
}

uint16_t hal_adc_read(hal_adc in) {
    adc_on();
    hal_pin_mode(in.pin, HAL_ANALOG);
    return (uint16_t)(convert(in.channel) * 65535 / 4095);
}

uint32_t hal_supply_mv(void) {
    adc_on();
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++)
        sum += convert(VREFINT);
    return (VREFINT_MV * 16 * 4095 + sum / 2) / sum;
}
