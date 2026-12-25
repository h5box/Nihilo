/* SPDX-License-Identifier: Apache-2.0
 * Repro 08-31: Klipper src/stm32/stm32g4.c:139 unconditionally sets PWR_CR3.APC
 * (bit 10) at boot in Run mode with all PWR_PUCRx/PWR_PDCRx = 0 and never
 * enters Standby/Shutdown. Per RM0440 6.4.3 p. 217 & RM0444 4.4.3, APC only
 * applies PWR_PUCRx/PDCRx pulls in Standby and Shutdown modes (same as EWUPx
 * and RRS already accepted by power.c:323). */
#include <stdint.h>

#define REG32(a) (*(volatile uint32_t *)(a))

#define RCC_AHB2ENR  REG32(0x4002104Cu)
#define RCC_APB1ENR1 REG32(0x40021058u)
#define PWR_CR3      REG32(0x40007008u)
#define GPIOA_MODER  REG32(0x48000000u)
#define GPIOA_AFRL   REG32(0x48000020u)

#define USART2_CR1   REG32(0x40004400u)
#define USART2_BRR   REG32(0x4000440Cu)
#define USART2_ISR   REG32(0x4000441Cu)
#define USART2_TDR   REG32(0x40004428u)

int main(void) {
    RCC_AHB2ENR |= (1u << 0);                /* GPIOA */
    RCC_APB1ENR1 |= (1u << 28) | (1u << 17); /* PWR | USART2 */
    (void)RCC_APB1ENR1;

    /* Exact Klipper src/stm32/stm32g4.c:139 write in Run mode: */
    PWR_CR3 |= (1u << 10);                   /* APC (all PUCRx/PDCRx == 0) */

    GPIOA_AFRL = (GPIOA_AFRL & ~(0xFFu << 8)) | (7u << 8) | (7u << 12);
    GPIOA_MODER = (GPIOA_MODER & ~(0xFu << 4)) | (2u << 4) | (2u << 6);

    USART2_BRR = 170000000u / 115200u;
    USART2_CR1 = (1u << 0) | (1u << 3);      /* UE | TE */

    const char *s = "OK\n";
    while (*s) {
        while (!(USART2_ISR & (1u << 7))) {}
        USART2_TDR = (uint8_t)*s++;
    }
    for (;;) {}
}
