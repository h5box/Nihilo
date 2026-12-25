/* SPDX-License-Identifier: Apache-2.0
 * Repro 08-28: embassy-stm32 (src/dma/dmamux.rs:10-20) unconditionally sets
 * DMAMUX_CxCR.EGE=1 (bit 9) on every STM32G0/G4 DMA channel setup while SE=0,
 * SOIE=0, and all DMAMUX_RGxCR=0. Per RM0440 13.3.2/13.4.3 & RM0444 11.3.2/11.4.3,
 * dmamux_evt feeds only DMAMUX sync/request-generator inputs (both refused when
 * enabled), so EGE=1 alone has no observable effect. */
#include <stdint.h>

#define REG32(a) (*(volatile uint32_t *)(a))

#define RCC_AHB1ENR   REG32(0x40021048u)
#define RCC_AHB2ENR   REG32(0x4002104Cu)
#define RCC_APB1ENR1  REG32(0x40021058u)
#define GPIOA_MODER   REG32(0x48000000u)
#define GPIOA_AFRL    REG32(0x48000020u)

#define DMA1_CCR1     REG32(0x40020008u)
#define DMA1_CNDTR1   REG32(0x4002000Cu)
#define DMA1_CPAR1    REG32(0x40020010u)
#define DMA1_CMAR1    REG32(0x40020014u)
#define DMAMUX1_C0CR  REG32(0x40020800u)

#define USART2_CR1    REG32(0x40004400u)
#define USART2_CR3    REG32(0x40004408u)
#define USART2_BRR    REG32(0x4000440Cu)
#define USART2_TDR    0x40004428u

static const char msg[] = "OK\n";

int main(void) {
    RCC_AHB1ENR |= (1u << 0) | (1u << 2); /* DMA1 | DMAMUX1 */
    RCC_AHB2ENR |= (1u << 0);             /* GPIOA */
    RCC_APB1ENR1 |= (1u << 17);           /* USART2 */
    (void)RCC_APB1ENR1;

    GPIOA_AFRL = (GPIOA_AFRL & ~(0xFFu << 8)) | (7u << 8) | (7u << 12);
    GPIOA_MODER = (GPIOA_MODER & ~(0xFu << 4)) | (2u << 4) | (2u << 6);

    USART2_BRR = 170000000u / 115200u;
    USART2_CR3 = (1u << 7); /* DMAT */
    USART2_CR1 = (1u << 0) | (1u << 3); /* UE | TE */

    /* Exact embassy-stm32 src/dma/dmamux.rs:10-20 sequence:
     * DMAREQ_ID=27 (USART2_TX, RM0440 Table 93) + EGE=1 (bit 9), SE=0, SOIE=0. */
    DMAMUX1_C0CR = 27u;
    DMAMUX1_C0CR |= (1u << 9);

    DMA1_CPAR1 = USART2_TDR;
    DMA1_CMAR1 = (uint32_t)(uintptr_t)msg;
    DMA1_CNDTR1 = 3u;
    DMA1_CCR1 = (1u << 7) | (1u << 4) | (1u << 0); /* MINC | DIR(M->P) | EN */

    for (;;) {}
}
