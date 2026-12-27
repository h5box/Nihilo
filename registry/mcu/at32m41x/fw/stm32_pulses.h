/* stm32_pulses.h - the channel of the DMA that hal_pulses.c has to itself: the last one. RM chapter 9. */
#ifndef STM32_PULSES_H
#define STM32_PULSES_H

#define DMA 0x40026000u
#define CHANNEL 7
#define DMA_CLOCK BIT(22)
#define DMAMUX_CCR (0x40026104u + 4 * (CHANNEL - 1))
/* RM 9.5.7: DMA_MUXSEL has the requests go through the multiplexer. */
#define DMAMUX_ON() io_put(0x40026100u, 1)
enum { IRQ_DMA = 17 };
#define DMA_IRQHandler DMA1_Channel7_IRQHandler

/* TMRx_OVERFLOW, RM table 9-3 */
static const uint8_t requests[] = {
    [HAL_TMR1] = 46, [HAL_TMR3] = 65, [HAL_TMR4] = 71, [HAL_TMR9] = 79, [HAL_TMR10] = 83, [HAL_TMR11] = 85,
};

#endif
