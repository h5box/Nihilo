/* SPDX-License-Identifier: Apache-2.0
 * Minimal repro for 08-13: STM32F405 ADC_COMMON (0x40012300) is gated only on
 * RCC_APB2ENR.ADC1EN (bit 8), so enabling ADC3 (bit 10) alone and writing
 * ADC_CCR (as ST HAL_ADC_Init() does) faults with ADC_COMMON clock off.
 */
#include <stdint.h>

#define REG32(addr) (*(volatile uint32_t *)(addr))

#define RCC_AHB1ENR REG32(0x40023830u)
#define RCC_APB2ENR REG32(0x40023844u)
#define GPIOA_MODER REG32(0x40020000u)
#define GPIOC_MODER REG32(0x40020800u)
#define GPIOC_BSRR  REG32(0x40020818u)

#define ADC3_SR     REG32(0x40012200u)
#define ADC3_CR2    REG32(0x40012208u)
#define ADC3_SQR3   REG32(0x40012234u)
#define ADC3_DR     REG32(0x4001224Cu)
#define ADC_CCR     REG32(0x40012304u)

int main(void) {
    /* Clock GPIOA (PA0 = ADC3_IN0), GPIOC (PC7 = DONE), and ADC3 ONLY (bit 10). */
    RCC_AHB1ENR |= (1u << 0) | (1u << 2);
    RCC_APB2ENR |= (1u << 10);
    (void)RCC_APB2ENR;

    /* PA0 analog input, PC7 push-pull output. */
    GPIOA_MODER |= (3u << 0);
    GPIOC_MODER = (GPIOC_MODER & ~(3u << 14)) | (1u << 14);

    /* Configure ADC prescaler via shared ADC_CCR (RM0090 13.13.4), as HAL_ADC_Init() does. */
    ADC_CCR = (ADC_CCR & ~(3u << 16)) | (1u << 16); /* ADCPRE = PCLK2 / 4 */

    /* Perform one single conversion of ADC3 channel 0 (PA0 = ~1.65 V). */
    ADC3_SQR3 = 0u;
    ADC3_CR2 = (1u << 0); /* ADON */
    for (volatile uint32_t i = 0; i < 2000u; i++) { /* > 3 us tSTAB (DS table 67) */
    }
    ADC3_CR2 |= (1u << 30); /* SWSTART */
    while (!(ADC3_SR & (1u << 1))) {
    }
    uint32_t sample = ADC3_DR;
    if (sample > 1500u && sample < 2600u)
        GPIOC_BSRR = (1u << 7);

    for (;;) {
    }
}
