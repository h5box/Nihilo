/* stm32_vectors.h - the interrupts of the STM32F405, RM0090 table 61; what stands empty there is `unexpected` in
 * startup.c. */
#ifndef STM32_VECTORS_H
#define STM32_VECTORS_H

/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define INTERRUPTS(V) \
    V(0, WWDG_IRQHandler) V(1, PVD_IRQHandler) V(2, TAMP_STAMP_IRQHandler) V(3, RTC_WKUP_IRQHandler) \
    V(4, FLASH_IRQHandler) V(5, RCC_IRQHandler) V(6, EXTI0_IRQHandler) V(7, EXTI1_IRQHandler) V(8, EXTI2_IRQHandler) \
    V(9, EXTI3_IRQHandler) V(10, EXTI4_IRQHandler) V(11, DMA1_Stream0_IRQHandler) V(12, DMA1_Stream1_IRQHandler) \
    V(13, DMA1_Stream2_IRQHandler) V(14, DMA1_Stream3_IRQHandler) V(15, DMA1_Stream4_IRQHandler) \
    V(16, DMA1_Stream5_IRQHandler) V(17, DMA1_Stream6_IRQHandler) V(18, ADC_IRQHandler) V(19, CAN1_TX_IRQHandler) \
    V(20, CAN1_RX0_IRQHandler) V(21, CAN1_RX1_IRQHandler) V(22, CAN1_SCE_IRQHandler) V(23, EXTI9_5_IRQHandler) \
    V(24, TIM1_BRK_TIM9_IRQHandler) V(25, TIM1_UP_TIM10_IRQHandler) V(26, TIM1_TRG_COM_TIM11_IRQHandler) \
    V(27, TIM1_CC_IRQHandler) V(28, TIM2_IRQHandler) V(29, TIM3_IRQHandler) V(30, TIM4_IRQHandler) \
    V(31, I2C1_EV_IRQHandler) V(32, I2C1_ER_IRQHandler) V(33, I2C2_EV_IRQHandler) V(34, I2C2_ER_IRQHandler) \
    V(35, SPI1_IRQHandler) V(36, SPI2_IRQHandler) V(37, USART1_IRQHandler) V(38, USART2_IRQHandler) \
    V(39, USART3_IRQHandler) V(40, EXTI15_10_IRQHandler) V(41, RTC_Alarm_IRQHandler) V(42, OTG_FS_WKUP_IRQHandler) \
    V(43, TIM8_BRK_TIM12_IRQHandler) V(44, TIM8_UP_TIM13_IRQHandler) V(45, TIM8_TRG_COM_TIM14_IRQHandler) \
    V(46, TIM8_CC_IRQHandler) V(47, DMA1_Stream7_IRQHandler) V(48, FSMC_IRQHandler) V(49, SDIO_IRQHandler) \
    V(50, TIM5_IRQHandler) V(51, SPI3_IRQHandler) V(52, UART4_IRQHandler) V(53, UART5_IRQHandler) \
    V(54, TIM6_DAC_IRQHandler) V(55, TIM7_IRQHandler) V(56, DMA2_Stream0_IRQHandler) V(57, DMA2_Stream1_IRQHandler) \
    V(58, DMA2_Stream2_IRQHandler) V(59, DMA2_Stream3_IRQHandler) V(60, DMA2_Stream4_IRQHandler) \
    V(63, CAN2_TX_IRQHandler) V(64, CAN2_RX0_IRQHandler) V(65, CAN2_RX1_IRQHandler) V(66, CAN2_SCE_IRQHandler) \
    V(67, OTG_FS_IRQHandler) V(68, DMA2_Stream5_IRQHandler) V(69, DMA2_Stream6_IRQHandler) \
    V(70, DMA2_Stream7_IRQHandler) V(71, USART6_IRQHandler) V(72, I2C3_EV_IRQHandler) V(73, I2C3_ER_IRQHandler) \
    V(74, OTG_HS_EP1_OUT_IRQHandler) V(75, OTG_HS_EP1_IN_IRQHandler) V(76, OTG_HS_WKUP_IRQHandler) \
    V(77, OTG_HS_IRQHandler) V(80, RNG_IRQHandler) V(81, FPU_IRQHandler)
/* clang-format on */
enum { INTERRUPT_COUNT = 82 };

#endif
