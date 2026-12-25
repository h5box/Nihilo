/* SPDX-License-Identifier: Apache-2.0
 * Repro 08-26 (Weight A): STM32F405 RM0090 26.6.20 Table 149 & stm32f405xx.h:
 *   RTC_CR  = 0x40002808 (offset 0x08)
 *   RTC_SSR = 0x40002828 (offset 0x28)
 * Nihilo stm32f4/soc/rtc.c:10,14 (and stm32f4/fw/hal_sleep.c:22,30) use G4/G0
 * offsets (RTC_SSR=0x08, RTC_CR=0x18), faulting every external STM32F4 RTC
 * driver on RTC_CR and leaving RTC_SSR=0 forever (and breaking hal_sleep on
 * real STM32F405 silicon). */
#include <stdint.h>

#define REG32(a) (*(volatile uint32_t *)(a))

#define RCC_AHB1ENR REG32(0x40023830u)
#define RCC_APB1ENR REG32(0x40023840u)
#define RCC_BDCR    REG32(0x40023870u)
#define RCC_CSR     REG32(0x40023874u)
#define PWR_CR      REG32(0x40007000u)

#define RTC_CR      REG32(0x40002808u) /* RM0090 Table 149: offset 0x08 */
#define RTC_WPR     REG32(0x40002824u) /* RM0090 Table 149: offset 0x24 */
#define RTC_SSR     REG32(0x40002828u) /* RM0090 Table 149: offset 0x28 */

#define GPIOC_MODER REG32(0x40020800u)
#define GPIOC_BSRR  REG32(0x40020818u)

int main(void) {
    RCC_AHB1ENR |= (1u << 2);            /* GPIOC */
    GPIOC_MODER = (GPIOC_MODER & ~(3u << 14)) | (1u << 14);

    RCC_APB1ENR |= (1u << 28);           /* PWREN */
    (void)RCC_APB1ENR;
    PWR_CR |= (1u << 8);                 /* DBP */

    RCC_CSR |= (1u << 0);                /* LSION (32 kHz) */
    while (!(RCC_CSR & (1u << 1))) {}    /* LSIRDY */
    RCC_BDCR = (2u << 8) | (1u << 15);   /* RTCSEL=LSI | RTCEN */

    /* Unlock RTC and set BYPSHAD (bit 5) in real RTC_CR (0x08). */
    RTC_WPR = 0xCAu;
    RTC_WPR = 0x53u;
    RTC_CR = (1u << 5);                  /* BYPSHAD */
    RTC_WPR = 0xFFu;

    /* Verify BYPSHAD took effect and real RTC_SSR (0x28) ticks. */
    if (RTC_CR & (1u << 5)) {
        uint32_t s0 = RTC_SSR;
        while (RTC_SSR == s0) {}
        GPIOC_BSRR = (1u << 7);          /* DONE = HIGH */
    }
    for (;;) {}
}
