/* stm32_pulses.h - the channel of the DMA that hal_pulses.c has to itself. */
#ifndef STM32_PULSES_H
#define STM32_PULSES_H

/* The last channel of the second controller, which nothing else here uses: channel 11 of the multiplexer
 * on the G431 and 13 on the G474 (RM 13.3.2). The STM32G031 has one controller with five. */
#ifdef STM32G031
#define DMA 0x40020000u
#define CHANNEL 5
#define DMA_CLOCK BIT(0) /* of DMAMUX1 as well */
#else
#define DMA 0x40020400u
#define CHANNEL 6
#define DMA_CLOCK (BIT(1) | BIT(2)) /* DMA2 and DMAMUX1 */
#endif
#ifdef STM32G031
#define DMAMUX_CCR (0x40020800u + 4 * 4)
#elif defined STM32G474
#define DMAMUX_CCR (0x40020800u + 4 * 13)
#else
#define DMAMUX_CCR (0x40020800u + 4 * 11)
#endif
#ifdef STM32G031
enum { IRQ_DMA = 11 };
#define DMA_IRQHandler DMA1_Ch4_5_DMAMUX1_OVR_IRQHandler
#else
enum { IRQ_DMA = 97 };
#define DMA_IRQHandler DMA2_Channel6_IRQHandler
#endif

/* TIMx_UP, RM table 93 and RM0444 table 55 */
static const uint8_t requests[] = {
#ifdef STM32G031
    [HAL_TIM1] = 25, [HAL_TIM2] = 31, [HAL_TIM3] = 37, [HAL_TIM16] = 46, [HAL_TIM17] = 49,
#else
    [HAL_TIM1] = 46, [HAL_TIM8] = 53,  [HAL_TIM2] = 60,  [HAL_TIM3] = 65,
    [HAL_TIM4] = 71, [HAL_TIM15] = 79, [HAL_TIM16] = 83, [HAL_TIM17] = 85,
#ifdef STM32G474
    [HAL_TIM5] = 76, [HAL_TIM20] = 90,
#endif
#endif
};

#endif
