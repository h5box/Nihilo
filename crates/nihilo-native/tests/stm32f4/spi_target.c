/* spi_target.c - SPI1 as a target (RM chapter 28), see spi_controller.h. */
#include "rig.h"

#define SPI1_ 0x40013000u
#define PCLK 84e6
#define TOO_FAST 45e6 /* DS table 55: 42 MHz */
enum { FRAME8 = 0, FRAME16 = 0, WIDE = 1 << 11, DEEP = 1, KEPT = 1, IRQ_SPI1 = 35 };

static void spi_pins(void) {
    set_bits(RCC_APB2ENR, BIT(12));
    set(AFR(A, 4), 5 << 16 | 5 << 20 | 5 << 24 | 5u << 28);
    set(MODER(A), 0xabffaaff);
}

/* Streams 0 and 3 of DMA2, channel 3 */
#define DMA_BOTH(count, from, to)                                                                                      \
    do {                                                                                                               \
        set_bits(RCC_AHB1ENR, BIT(22));                                                                                \
        for (int n = 0; n < 4; n += 3) {                                                                               \
            set(DMA_PAR(DMA2, n), SPI1_ + DR);                                                                         \
            set(DMA_MAR(DMA2, n, 0), n ? (from) : (to));                                                               \
            set(DMA_NDTR(DMA2, n), count);                                                                             \
            set(DMA_CR(DMA2, n), 3 << 25 | 1 << 10 | (n ? 1 << 6 : 0) | 1);                                            \
        }                                                                                                              \
    } while (0)

#include "spi_controller.h"
