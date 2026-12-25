/* SPDX-License-Identifier: Apache-2.0
 * Repro 08-27: embassy-stm32 (src/usart/mod.rs:2812) unconditionally writes
 * USART_CR3.WUS = 0b11 (Rxne, bits 21:20) during configure() on all STM32G0/G4
 * USARTs even when USART_CR1.UESM=0 and USART_CR3.WUFIE=0 (normal Run mode).
 * Per RM0440 40.8.3 & RM0444 33.8.3, WUS has no effect when UESM=0. */
#include <stdint.h>

#define REG32(a) (*(volatile uint32_t *)(a))

#define RCC_AHB2ENR  REG32(0x4002104Cu)
#define RCC_APB1ENR1 REG32(0x40021058u)
#define GPIOA_MODER  REG32(0x48000000u)
#define GPIOA_AFRL   REG32(0x48000020u)

#define USART2_CR1   REG32(0x40004400u)
#define USART2_CR3   REG32(0x40004408u)
#define USART2_BRR   REG32(0x4000440Cu)
#define USART2_ISR   REG32(0x4000441Cu)
#define USART2_TDR   REG32(0x40004428u)

int main(void) {
    RCC_AHB2ENR |= (1u << 0);   /* GPIOA */
    RCC_APB1ENR1 |= (1u << 17); /* USART2 */
    (void)RCC_APB1ENR1;

    GPIOA_AFRL = (GPIOA_AFRL & ~(0xFFu << 8)) | (7u << 8) | (7u << 12);
    GPIOA_MODER = (GPIOA_MODER & ~(0xFu << 4)) | (2u << 4) | (2u << 6);

    USART2_BRR = 170000000u / 115200u;
    /* Exact embassy-stm32 src/usart/mod.rs:2812 write (WUS=0b11, UESM=0, WUFIE=0): */
    USART2_CR3 = (3u << 20);
    USART2_CR1 = (1u << 0) | (1u << 3) | (1u << 2); /* UE | TE | RE (UESM=0) */

    const char *s = "OK\n";
    while (*s) {
        while (!(USART2_ISR & (1u << 7))) {}
        USART2_TDR = (uint8_t)*s++;
    }
    for (;;) {}
}
