/* SPDX-License-Identifier: Apache-2.0
 * Repro 08-32: ST's own LL_GPIO_Init() (stm32g0xx/g4xx/f4xx_ll_gpio.c) writes
 * MODER = AF before writing AFRH. On PA8 (whose reset AFR=0 is MCO, unmodelled
 * in Nihilo), stm32/soc/pins.c:274 & stm32f4/soc/pins.c:183 fault immediately
 * instead of waiting FUNCTION_GRACE (100 us) like !any on the line above,
 * breaking unmodified AM32 (GEN_G031) and any LL_GPIO_Init() call on PA8. */
#include <stdint.h>

#define REG32(a) (*(volatile uint32_t *)(a))

#define RCC_AHB2ENR  REG32(0x4002104Cu)
#define RCC_APB1ENR1 REG32(0x40021058u)
#define GPIOA_MODER  REG32(0x48000000u)
#define GPIOA_AFRL   REG32(0x48000020u)
#define GPIOA_AFRH   REG32(0x48000024u)

#define USART2_CR1   REG32(0x40004400u)
#define USART2_BRR   REG32(0x4000440Cu)
#define USART2_ISR   REG32(0x4000441Cu)
#define USART2_TDR   REG32(0x40004428u)

int main(void) {
    RCC_AHB2ENR |= (1u << 0);   /* GPIOA */
    RCC_APB1ENR1 |= (1u << 17); /* USART2 */
    (void)RCC_APB1ENR1;

    /* Exact LL_GPIO_Init() sequence on PA8: MODER = AF first, then AFRH = AF6 (TIM1_CH1).
     * Reset AFRH[3:0] = 0 (AF0 = MCO, unmodelled) exists for ~2 cycles in between. */
    GPIOA_MODER = (GPIOA_MODER & ~(3u << 16)) | (2u << 16);
    GPIOA_AFRH  = (GPIOA_AFRH  & ~(0xFu << 0)) | (6u << 0);

    GPIOA_AFRL = (GPIOA_AFRL & ~(0xFFu << 8)) | (7u << 8) | (7u << 12);
    GPIOA_MODER = (GPIOA_MODER & ~(0xFu << 4)) | (2u << 4) | (2u << 6);

    USART2_BRR = 170000000u / 115200u;
    USART2_CR1 = (1u << 0) | (1u << 3) | (1u << 2);

    const char *s = "OK\n";
    while (*s) {
        while (!(USART2_ISR & (1u << 7))) {}
        USART2_TDR = (uint8_t)*s++;
    }
    for (;;) {}
}
