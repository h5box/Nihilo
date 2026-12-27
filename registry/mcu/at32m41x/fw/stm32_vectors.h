/* stm32_vectors.h - the interrupts of an AT32M41x, RM table 7-1, with the names that Artery's library gives them. */
#ifndef STM32_VECTORS_H
#define STM32_VECTORS_H

/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define INTERRUPTS(V) \
    V(0, WWDT_IRQHandler) V(1, PVM_IRQHandler) V(2, TAMP_STAMP_IRQHandler) V(3, ERTC_WKUP_IRQHandler) \
    V(4, FLASH_IRQHandler) V(5, CRM_IRQHandler) V(6, EXINT0_IRQHandler) V(7, EXINT1_IRQHandler) \
    V(8, EXINT2_IRQHandler) V(9, EXINT3_IRQHandler) V(10, EXINT4_IRQHandler) V(11, DMA1_Channel1_IRQHandler) \
    V(12, DMA1_Channel2_IRQHandler) V(13, DMA1_Channel3_IRQHandler) V(14, DMA1_Channel4_IRQHandler) \
    V(15, DMA1_Channel5_IRQHandler) V(16, DMA1_Channel6_IRQHandler) V(17, DMA1_Channel7_IRQHandler) \
    V(18, ADC1_2_IRQHandler) V(19, CAN1_TX_IRQHandler) V(20, CAN1_RX_IRQHandler) V(21, CAN1_STAT_IRQHandler) \
    V(22, CAN1_ERR_IRQHandler) V(23, EXINT9_5_IRQHandler) V(24, TMR1_BRK_TMR9_IRQHandler) \
    V(25, TMR1_OVF_TMR10_IRQHandler) V(26, TMR1_TRG_HALL_TMR11_IRQHandler) V(27, TMR1_CH_IRQHandler) \
    V(29, TMR3_GLOBAL_IRQHandler) V(30, TMR4_GLOBAL_IRQHandler) V(31, I2C1_EVT_IRQHandler) \
    V(32, I2C1_ERR_IRQHandler) V(33, I2C2_EVT_IRQHandler) V(34, I2C2_ERR_IRQHandler) V(35, SPI1_IRQHandler) \
    V(36, SPI2_IRQHandler) V(37, USART1_IRQHandler) V(38, USART2_IRQHandler) V(40, EXINT15_10_IRQHandler) \
    V(41, ERTCAlarm_IRQHandler) V(54, TMR6_DAC_GLOBAL_IRQHandler) V(55, TMR7_GLOBAL_IRQHandler) \
    V(64, CMP2_1_IRQHandler) V(81, FPU_IRQHandler) V(94, DMAMUX_IRQHandler)
/* clang-format on */
enum { INTERRUPT_COUNT = 95 };

#endif
