/* stm32_vectors.h - the interrupts of an STM32F103 of medium density, RM0008 Rev 9 table 53, for the startup.c that the
 * STM32F4 lends. */
#ifndef STM32_VECTORS_H
#define STM32_VECTORS_H

/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define INTERRUPTS(V) \
    V(0, WWDG_IRQHandler) V(1, PVD_IRQHandler) V(2, TAMPER_IRQHandler) V(3, RTC_IRQHandler) V(4, FLASH_IRQHandler) \
    V(5, RCC_IRQHandler) V(6, EXTI0_IRQHandler) V(7, EXTI1_IRQHandler) V(8, EXTI2_IRQHandler) V(9, EXTI3_IRQHandler) \
    V(10, EXTI4_IRQHandler) V(11, DMA1_Channel1_IRQHandler) V(12, DMA1_Channel2_IRQHandler) \
    V(13, DMA1_Channel3_IRQHandler) V(14, DMA1_Channel4_IRQHandler) V(15, DMA1_Channel5_IRQHandler) \
    V(16, DMA1_Channel6_IRQHandler) V(17, DMA1_Channel7_IRQHandler) V(18, ADC1_2_IRQHandler) \
    V(19, USB_HP_CAN1_TX_IRQHandler) V(20, USB_LP_CAN1_RX0_IRQHandler) V(21, CAN1_RX1_IRQHandler) \
    V(22, CAN1_SCE_IRQHandler) V(23, EXTI9_5_IRQHandler) V(24, TIM1_BRK_IRQHandler) V(25, TIM1_UP_IRQHandler) \
    V(26, TIM1_TRG_COM_IRQHandler) V(27, TIM1_CC_IRQHandler) V(28, TIM2_IRQHandler) V(29, TIM3_IRQHandler) \
    V(30, TIM4_IRQHandler) V(31, I2C1_EV_IRQHandler) V(32, I2C1_ER_IRQHandler) V(33, I2C2_EV_IRQHandler) \
    V(34, I2C2_ER_IRQHandler) V(35, SPI1_IRQHandler) V(36, SPI2_IRQHandler) V(37, USART1_IRQHandler) \
    V(38, USART2_IRQHandler) V(39, USART3_IRQHandler) V(40, EXTI15_10_IRQHandler) V(41, RTC_Alarm_IRQHandler) \
    V(42, USBWakeUp_IRQHandler)
/* clang-format on */
enum { INTERRUPT_COUNT = 43 };

#endif
