/* hal_adc_g0.c - hal_adc_read() and hal_supply_mv() for the STM32G031. RM is RM0444 Rev 6, chapter 15, DS
 * its datasheet, DS12992 Rev 4. */
#include "stm32.h"

#define ADC 0x40012400u
#define ADC_ISR (ADC + 0x00)
#define ADRDY BIT(0)
#define EOC BIT(2)
#define EOCAL BIT(11)
#define CCRDY BIT(13)
#define ADC_CR (ADC + 0x08)
#define ADEN BIT(0)
#define ADSTART BIT(2)
#define ADVREGEN BIT(28)
#define ADCAL BIT(31)
#define ADC_CFGR2 (ADC + 0x10)
#define ADC_SMPR (ADC + 0x14)
#define ADC_CHSELR (ADC + 0x28)
#define ADC_DR (ADC + 0x40)
#define ADC_CALFACT (ADC + 0xb4)
#define ADC_CCR (ADC + 0x308)
#define VREFEN BIT(22)
enum { VREFINT = 13 };

static void wait_for(uint32_t bit) {
    if (!turns(ADC_ISR, bit, bit, 1000))
        io_give_up();
}

/* The converter goes at half the clock of the bus, 32 of the 35 MHz that it may. Pins are connected for 39.5
 * of its cycles, which is 1.2 us, the reference for 160.5, as DS table 27 wants 4 us. */
#define PCLK_2 (1u << 30)
/* RM 15.4.6: each start wakes the converter first, which forgets after 100 us (DS table 59, tIDLE). */
#define LFTRIG BIT(29)
#define SAMPLING (5u | 7u << 4 | BIT(8 + VREFINT))

/* RM 15.3.2 to 15.3.4 */
static void adc_on(void) {
    if (io_get(RCC_APB2ENR) & BIT(20))
        return;
    io_set(RCC_APB2ENR, BIT(20));
    io_get(RCC_APB2ENR);
    io_put(ADC_CFGR2, PCLK_2 | LFTRIG);
    io_put(ADC_CR, ADVREGEN);
    hal_delay_us(21); /* DS table 59: 20 us */
    io_put(ADC_CR, ADVREGEN | ADCAL);
    wait_for(EOCAL);
    uint32_t factor = io_get(ADC_CALFACT);
    hal_delay_us(1); /* RM 15.12.3: 4 cycles of the converter between ADCAL and ADEN */
    io_put(ADC_CR, ADVREGEN | ADEN);
    wait_for(ADRDY);
    io_put(ADC_CALFACT, factor < 0x7f ? factor + 1 : factor); /* RM 15.3.3: one is missing. */
    io_put(ADC_SMPR, SAMPLING);
    io_put(ADC_CCR, VREFEN);
    hal_delay_us(12); /* DS table 27: until the reference is there */
}

/* One conversion, 0..4095 */
static uint32_t convert(uint32_t channel) {
    io_put(ADC_ISR, CCRDY | EOC);
    if (io_get(ADC_CHSELR) != BIT(channel)) {
        io_put(ADC_CHSELR, BIT(channel));
        wait_for(CCRDY); /* RM 15.3.8: a start before that is lost. */
    }
    io_put(ADC_CR, ADVREGEN | ADSTART); /* the other bits do nothing when written 0 */
    wait_for(EOC);
    return io_get(ADC_DR);
}

uint16_t hal_adc_read(hal_adc in) {
    adc_on();
    hal_pin_mode(in.pin, HAL_ANALOG);
    return (uint16_t)(convert(in.channel) * 65535 / 4095);
}

/* The maker measured the reference at 3.0 V, DS table 5. */
#define VREFINT_CAL 0x1fff75aau

uint32_t hal_supply_mv(void) {
    adc_on();
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++)
        sum += convert(VREFINT);
    return (3000 * 16 * io_get16(VREFINT_CAL) + sum / 2) / sum;
}
