/* SPDX-License-Identifier: Apache-2.0
 * Minimal repro for 08-15: ChibiOS STM32 USARTv1/v2/v3 serial & UART drivers
 * (hal_serial_lld.c, hal_uart_lld.c) unconditionally set USART_CR2.LBDIE (bit 6)
 * with LINEN=0 on normal asynchronous serial ports.
 */
#include <stdint.h>

#define REG32(addr) (*(volatile uint32_t *)(addr))

#define RCC_AHB2ENR  REG32(0x4002104Cu)
#define RCC_APB1ENR1 REG32(0x40021058u)
#define GPIOA_MODER  REG32(0x48000000u)
#define GPIOA_AFRL   REG32(0x48000020u)

#define USART2_CR1   REG32(0x40004400u)
#define USART2_CR2   REG32(0x40004404u)
#define USART2_BRR   REG32(0x4000440Cu)
#define USART2_ISR   REG32(0x4000441Cu)
#define USART2_TDR   REG32(0x40004428u)

int main(void) {
    RCC_AHB2ENR |= (1u << 0);   /* GPIOA */
    RCC_APB1ENR1 |= (1u << 17); /* USART2 */
    (void)RCC_APB1ENR1;

    /* PA2 = AF7 (USART2_TX), PA3 = AF7 (USART2_RX) */
    GPIOA_AFRL = (GPIOA_AFRL & ~(0xFFu << 8)) | (7u << 8) | (7u << 12);
    GPIOA_MODER = (GPIOA_MODER & ~(0xFu << 4)) | (2u << 4) | (2u << 6);

    USART2_BRR = 170000000u / 115200u; /* 170 MHz HCLK -> 115200 baud */
    /* Identical to ChibiOS USARTv3 hal_serial_lld.c:291 (LBDIE=1, LINEN=0): */
    USART2_CR2 = (1u << 6);
    USART2_CR1 = (1u << 0) | (1u << 3) | (1u << 2); /* UE | TE | RE */

    const char *s = "OK\n";
    while (*s) {
        while (!(USART2_ISR & (1u << 7))) {
        }
        USART2_TDR = (uint8_t)*s++;
    }
    for (;;) {
    }
}
