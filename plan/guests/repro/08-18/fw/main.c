/* Repro 08-18: STM32G4/G0 HAL_RTC_Init() writes RTC_CR.TAMPALRM_TYPE (bit 30,
 * RTC_OUTPUT_TYPE_OPENDRAIN) even when RTC_OUTPUT_DISABLE (OSEL=00, TAMPOE=0,
 * COE=0). RM0440 37.6.7 / RM0444 30.6.7: TAMPALRM_TYPE only applies when the
 * TAMPALRM output is enabled; with OSEL=00 and TAMPOE=0 it has no effect. */
#include <stdint.h>

#define RCC_AHB2ENR  (*(volatile uint32_t *)0x4002104Cu)
#define RCC_APB1ENR1 (*(volatile uint32_t *)0x40021058u)
#define RCC_BDCR     (*(volatile uint32_t *)0x40021090u)
#define RCC_CSR      (*(volatile uint32_t *)0x40021094u)

#define PWR_CR1      (*(volatile uint32_t *)0x40007000u)

#define RTC_ICSR     (*(volatile uint32_t *)0x4000280Cu)
#define RTC_PRER     (*(volatile uint32_t *)0x40002810u)
#define RTC_WUTR     (*(volatile uint32_t *)0x40002814u)
#define RTC_CR       (*(volatile uint32_t *)0x40002818u)
#define RTC_WPR      (*(volatile uint32_t *)0x40002824u)
#define RTC_SR       (*(volatile uint32_t *)0x40002850u)
#define RTC_SCR      (*(volatile uint32_t *)0x4000285Cu)

#define GPIOA_MODER  (*(volatile uint32_t *)0x48000000u)
#define GPIOA_BSRR   (*(volatile uint32_t *)0x48000018u)

int main(void) {
    /* Enable GPIOA (PA5 output), PWR, and RTC APB clock. */
    RCC_AHB2ENR |= (1u << 0);
    GPIOA_MODER = (GPIOA_MODER & ~(3u << 10)) | (1u << 10);

    RCC_APB1ENR1 |= (1u << 28) | (1u << 10); /* PWREN | RTCAPBEN */
    PWR_CR1 |= (1u << 8);                    /* DBP: unlock backup domain */

    /* Start LSI (32 kHz) and clock RTC from LSI. */
    RCC_CSR |= (1u << 0);                    /* LSION */
    while (!(RCC_CSR & (1u << 1))) {}        /* LSIRDY */
    RCC_BDCR = (2u << 8) | (1u << 15);       /* RTCSEL=LSI | RTCEN */

    /* Standard STM32CubeG4 HAL_RTC_Init() sequence (stm32g4xx_hal_rtc.c:380-405):
     * OutPut=RTC_OUTPUT_DISABLE (OSEL=00, TAMPOE=0), OutPutType=OPENDRAIN (bit 30). */
    RTC_WPR = 0xCAu;
    RTC_WPR = 0x53u;

    RTC_ICSR |= (1u << 7);                   /* INIT=1 */
    while (!(RTC_ICSR & (1u << 6))) {}       /* INITF */
    RTC_PRER = (127u << 16) | 249u;          /* 32 kHz / 128 / 250 = 1 Hz */
    RTC_ICSR &= ~(1u << 7);                  /* INIT=0 */

    /* HAL_RTC_Init writes TAMPALRM_TYPE=1 (bit 30) with all outputs disabled. */
    RTC_CR = (1u << 30);

    /* Start a 10 ms wake-up timer (LSI/16 = 2 kHz, WUTR=19 -> 20 ticks = 10 ms). */
    while (!(RTC_ICSR & (1u << 2))) {}       /* WUTWF */
    RTC_WUTR = 19u;
    RTC_SCR = (1u << 2);                     /* CWUTF */
    RTC_CR |= (1u << 10);                    /* WUTE=1, WUCKSEL=000 (RTC/16) */
    RTC_WPR = 0xFFu;

    while (!(RTC_SR & (1u << 2))) {}         /* wait WUTF */
    GPIOA_BSRR = (1u << 5);                  /* PA5 HIGH */

    for (;;) {
        __asm__ volatile ("wfi");
    }
}
