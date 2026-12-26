/* spi_target.c - SPI1 as a target (RM chapter 42), see spi_controller.h. */
#include "rig.h"

#define SPI1_ 0x40013000u
#define PCLK (MHZ * 1e6)
/* DS table 89 of the STM32G474, 41 MHz; DS12992 table 70, 32 MHz */
#define TOO_FAST (MHZ > 64 ? 45e6 : 36e6)
enum { FRAME8 = 7 << 8 | 1 << 12, FRAME16 = 15 << 8, WIDE = 0, DEEP = 3, KEPT = 2 };

static void spi_pins(void) {
    set_bits(RCC_APB2ENR, BIT(12));
    set(AFR(A, 4), AF_SPI1 * 0x11110000u);
    set(MODER(A), 0xabffaaff);
}

#define DMA_BOTH(count, from, to)                                                                                      \
    do {                                                                                                               \
        set_bits(RCC_AHB1ENR, DMA_CLOCKS);                                                                             \
        set(DMAMUX(DMA2_MUX), DMA_SPI1_RX);                                                                            \
        set(DMAMUX(DMA2_MUX + 1), DMA_SPI1_RX + 1);                                                                    \
        set(CPAR(DMA2, 1), SPI1_ + DR);                                                                                \
        set(CPAR(DMA2, 2), SPI1_ + DR);                                                                                \
        set(CMAR(DMA2, 1), to);                                                                                        \
        set(CMAR(DMA2, 2), from);                                                                                      \
        set(CNDTR(DMA2, 1), count);                                                                                    \
        set(CNDTR(DMA2, 2), count);                                                                                    \
        set(CCR_(DMA2, 1), 128 | 1);                                                                                   \
        set(CCR_(DMA2, 2), 128 | 16 | 1);                                                                              \
    } while (0)

#include "spi_controller.h"
