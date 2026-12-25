/* f405.c - STM32F405: what this chip has. Addresses and sizes from RM0090 table 1, interrupts from table 61,
 * clock enables from chapter 7.3. The files of soc/ hold the rest, soc/chip.h says how they hang together. */
#define SOC stm32f405
/* The name itself is a macro in front of this file, but not that of its functions. */
#define SOC_(function) stm32f405##function
#define SOC_DECLARE() NH_SOC_DECLARE(stm32f405)
#define PADS_FILE "pads_f405.h"
#define PIN_VDD PIN_VDD_19 /* of four, joined on the board */

/* name, position in the vector table */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define IRQ_LIST(I) \
    I(WWDG, 0) I(PVD, 1) I(TAMP_STAMP, 2) I(RTC_WKUP, 3) I(FLASH, 4) I(RCC, 5) I(EXTI0, 6) I(EXTI1, 7) \
    I(EXTI2, 8) I(EXTI3, 9) I(EXTI4, 10) I(DMA1_STREAM0, 11) I(DMA1_STREAM1, 12) I(DMA1_STREAM2, 13) \
    I(DMA1_STREAM3, 14) I(DMA1_STREAM4, 15) I(DMA1_STREAM5, 16) I(DMA1_STREAM6, 17) I(ADC, 18) I(CAN1_TX, 19) \
    I(CAN1_RX0, 20) I(CAN1_RX1, 21) I(CAN1_SCE, 22) I(EXTI9_5, 23) I(TIM1_BRK_TIM9, 24) I(TIM1_UP_TIM10, 25) \
    I(TIM1_TRG_COM_TIM11, 26) I(TIM1_CC, 27) I(TIM2, 28) I(TIM3, 29) I(TIM4, 30) I(I2C1_EV, 31) I(I2C1_ER, 32) \
    I(I2C2_EV, 33) I(I2C2_ER, 34) I(SPI1, 35) I(SPI2, 36) I(USART1, 37) I(USART2, 38) I(USART3, 39) \
    I(EXTI15_10, 40) I(RTC_ALARM, 41) I(OTG_FS_WKUP, 42) I(TIM8_BRK_TIM12, 43) I(TIM8_UP_TIM13, 44) \
    I(TIM8_TRG_COM_TIM14, 45) I(TIM8_CC, 46) I(DMA1_STREAM7, 47) I(FSMC, 48) I(SDIO, 49) I(TIM5, 50) I(SPI3, 51) \
    I(UART4, 52) I(UART5, 53) I(TIM6_DAC, 54) I(TIM7, 55) I(DMA2_STREAM0, 56) I(DMA2_STREAM1, 57) \
    I(DMA2_STREAM2, 58) I(DMA2_STREAM3, 59) I(DMA2_STREAM4, 60) I(CAN2_TX, 63) I(CAN2_RX0, 64) I(CAN2_RX1, 65) \
    I(CAN2_SCE, 66) I(OTG_FS, 67) I(DMA2_STREAM5, 68) I(DMA2_STREAM6, 69) I(DMA2_STREAM7, 70) I(USART6, 71) \
    I(I2C3_EV, 72) I(I2C3_ER, 73) I(OTG_HS_EP1_OUT, 74) I(OTG_HS_EP1_IN, 75) I(OTG_HS_WKUP, 76) I(OTG_HS, 77) \
    I(RNG, 80) I(FPU, 81)
/* clang-format on */
enum { IRQS = 82 };

/* name, base, bytes, register that enables its clock, bit in it, kind, number among its kind */
#define BLOCK_LIST(B)                                                                                                  \
    B(GPIOA, 0x40020000, 0x400, AHB1, 0, gpio_kind, 0)                                                                 \
    B(GPIOB, 0x40020400, 0x400, AHB1, 1, gpio_kind, 1)                                                                 \
    B(GPIOC, 0x40020800, 0x400, AHB1, 2, gpio_kind, 2)                                                                 \
    B(GPIOD, 0x40020c00, 0x400, AHB1, 3, gpio_kind, 3)                                                                 \
    B(GPIOE, 0x40021000, 0x400, AHB1, 4, gpio_kind, 4)                                                                 \
    B(GPIOF, 0x40021400, 0x400, AHB1, 5, gpio_kind, 5)                                                                 \
    B(GPIOG, 0x40021800, 0x400, AHB1, 6, gpio_kind, 6)                                                                 \
    B(GPIOH, 0x40021c00, 0x400, AHB1, 7, gpio_kind, 7)                                                                 \
    B(GPIOI, 0x40022000, 0x400, AHB1, 8, gpio_kind, 8)                                                                 \
    B(CRC, 0x40023000, 0x400, AHB1, 12, absent, 0)                                                                     \
    B(RCC, 0x40023800, 0x400, FREE, 0, rcc_kind, 0)                                                                    \
    B(FLASH, 0x40023c00, 0x400, FREE, 0, flash_kind, 0)                                                                \
    B(BKPSRAM, 0x40024000, 0x1000, AHB1, 18, absent, 0)                                                                \
    B(DMA1, 0x40026000, 0x400, AHB1, 21, dma_kind, 0)                                                                  \
    B(DMA2, 0x40026400, 0x400, AHB1, 22, dma_kind, 1)                                                                  \
    B(OTG_HS, 0x40040000, 0x40000, AHB1, 29, absent, 0)                                                                \
    B(OTG_FS, 0x50000000, 0x40000, AHB2, 7, usb_kind, 0)                                                               \
    B(RNG, 0x50060800, 0x400, AHB2, 6, absent, 0)                                                                      \
    B(DBGMCU, 0xe0042000, 0x400, FREE, 0, debug_kind, 0)                                                               \
    B(FSMC, 0xa0000000, 0x1000, AHB3, 0, absent, 0)                                                                    \
    B(TIM2, 0x40000000, 0x400, APB1, 0, timer_kind, 1)                                                                 \
    B(TIM3, 0x40000400, 0x400, APB1, 1, timer_kind, 2)                                                                 \
    B(TIM4, 0x40000800, 0x400, APB1, 2, timer_kind, 3)                                                                 \
    B(TIM5, 0x40000c00, 0x400, APB1, 3, timer_kind, 4)                                                                 \
    B(TIM6, 0x40001000, 0x400, APB1, 4, timer_kind, 5)                                                                 \
    B(TIM7, 0x40001400, 0x400, APB1, 5, timer_kind, 6)                                                                 \
    B(TIM12, 0x40001800, 0x400, APB1, 6, timer_kind, 11)                                                               \
    B(TIM13, 0x40001c00, 0x400, APB1, 7, timer_kind, 12)                                                               \
    B(TIM14, 0x40002000, 0x400, APB1, 8, timer_kind, 13)                                                               \
    B(RTC, 0x40002800, 0x400, FREE, 0, rtc_kind, 0)                                                                    \
    B(WWDG, 0x40002c00, 0x400, APB1, 11, wwdg_kind, 0)                                                                 \
    B(IWDG, 0x40003000, 0x400, FREE, 0, iwdg_kind, 0)                                                                  \
    B(SPI2, 0x40003800, 0x400, APB1, 14, spi_kind, 1)                                                                  \
    B(SPI3, 0x40003c00, 0x400, APB1, 15, spi_kind, 2)                                                                  \
    B(USART2, 0x40004400, 0x400, APB1, 17, usart_kind, 1)                                                              \
    B(USART3, 0x40004800, 0x400, APB1, 18, usart_kind, 2)                                                              \
    B(UART4, 0x40004c00, 0x400, APB1, 19, usart_kind, 3)                                                               \
    B(UART5, 0x40005000, 0x400, APB1, 20, usart_kind, 4)                                                               \
    B(I2C1, 0x40005400, 0x400, APB1, 21, i2c_kind, 0)                                                                  \
    B(I2C2, 0x40005800, 0x400, APB1, 22, i2c_kind, 1)                                                                  \
    B(I2C3, 0x40005c00, 0x400, APB1, 23, i2c_kind, 2)                                                                  \
    B(CAN1, 0x40006400, 0x400, APB1, 25, can_kind, 0)                                                                  \
    B(CAN2, 0x40006800, 0x400, APB1, 26, can_kind, 1)                                                                  \
    B(PWR, 0x40007000, 0x400, APB1, 28, pwr_kind, 0)                                                                   \
    B(DAC, 0x40007400, 0x400, APB1, 29, dac_kind, 0)                                                                   \
    B(TIM1, 0x40010000, 0x400, APB2, 0, timer_kind, 0)                                                                 \
    B(TIM8, 0x40010400, 0x400, APB2, 1, timer_kind, 7)                                                                 \
    B(USART1, 0x40011000, 0x400, APB2, 4, usart_kind, 0)                                                               \
    B(USART6, 0x40011400, 0x400, APB2, 5, usart_kind, 5)                                                               \
    B(ADC1, 0x40012000, 0x100, APB2, 8, adc_kind, 0)                                                                   \
    B(ADC2, 0x40012100, 0x100, APB2, 9, adc_kind, 1)                                                                   \
    B(ADC3, 0x40012200, 0x100, APB2, 10, adc_kind, 2)                                                                  \
    B(ADC_COMMON, 0x40012300, 0x100, APB2, 8, adc_common_kind, 0)                                                      \
    B(SDIO, 0x40012c00, 0x400, APB2, 11, absent, 0)                                                                    \
    B(SPI1, 0x40013000, 0x400, APB2, 12, spi_kind, 0)                                                                  \
    B(SYSCFG, 0x40013800, 0x400, APB2, 14, syscfg_kind, 0)                                                             \
    B(EXTI, 0x40013c00, 0x400, FREE, 0, exti_kind, 0)                                                                  \
    B(TIM9, 0x40014000, 0x400, APB2, 16, timer_kind, 8)                                                                \
    B(TIM10, 0x40014400, 0x400, APB2, 17, timer_kind, 9)                                                               \
    B(TIM11, 0x40014800, 0x400, APB2, 18, timer_kind, 10)

/* name, channels, those with a complementary output, 32 bits, counts down and centred, can be a slave, its
 * interrupts for breaks, updates, triggers and channels, its first request for DMA */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define TIMER_LIST(T) \
    T(TIM1, 4, 3, false, true, true, TIM1_BRK_TIM9, TIM1_UP_TIM10, TIM1_TRG_COM_TIM11, TIM1_CC, REQ_TIM1_UP) \
    T(TIM2, 4, 0, true, true, true, TIM2, TIM2, TIM2, TIM2, REQ_TIM2_UP) \
    T(TIM3, 4, 0, false, true, true, TIM3, TIM3, TIM3, TIM3, REQ_TIM3_UP) \
    T(TIM4, 4, 0, false, true, true, TIM4, TIM4, TIM4, TIM4, REQ_TIM4_UP) \
    T(TIM5, 4, 0, true, true, true, TIM5, TIM5, TIM5, TIM5, REQ_TIM5_UP) \
    T(TIM6, 0, 0, false, false, false, TIM6_DAC, TIM6_DAC, TIM6_DAC, TIM6_DAC, REQ_TIM6_UP) \
    T(TIM7, 0, 0, false, false, false, TIM7, TIM7, TIM7, TIM7, REQ_TIM7_UP) \
    T(TIM8, 4, 3, false, true, true, TIM8_BRK_TIM12, TIM8_UP_TIM13, TIM8_TRG_COM_TIM14, TIM8_CC, REQ_TIM8_UP) \
    T(TIM9, 2, 0, false, false, true, TIM1_BRK_TIM9, TIM1_BRK_TIM9, TIM1_BRK_TIM9, TIM1_BRK_TIM9, 0) \
    T(TIM10, 1, 0, false, false, false, TIM1_UP_TIM10, TIM1_UP_TIM10, TIM1_UP_TIM10, TIM1_UP_TIM10, 0) \
    T(TIM11, 1, 0, false, false, false, TIM1_TRG_COM_TIM11, TIM1_TRG_COM_TIM11, TIM1_TRG_COM_TIM11, \
      TIM1_TRG_COM_TIM11, 0) \
    T(TIM12, 2, 0, false, false, true, TIM8_BRK_TIM12, TIM8_BRK_TIM12, TIM8_BRK_TIM12, TIM8_BRK_TIM12, 0) \
    T(TIM13, 1, 0, false, false, false, TIM8_UP_TIM13, TIM8_UP_TIM13, TIM8_UP_TIM13, TIM8_UP_TIM13, 0) \
    T(TIM14, 1, 0, false, false, false, TIM8_TRG_COM_TIM14, TIM8_TRG_COM_TIM14, TIM8_TRG_COM_TIM14, \
      TIM8_TRG_COM_TIM14, 0)
/* clang-format on */

/* The pads of the channels of the converters, each from channel 0 on: DS table 7, additional functions */
#define ADC_PADS_OF(a4, a5, a6, a7, a8, a9, a14, a15)                                                                  \
    { PA0 + 1, PA1 + 1, PA2 + 1, PA3 + 1, a4, a5, a6, a7, a8, a9, PC0 + 1, PC1 + 1, PC2 + 1, PC3 + 1, a14, a15 }
#define ADC_PADS                                                                                                       \
    ADC_PADS_OF(PA4 + 1, PA5 + 1, PA6 + 1, PA7 + 1, PB0 + 1, PB1 + 1, PC4 + 1, PC5 + 1),                               \
        ADC_PADS_OF(PA4 + 1, PA5 + 1, PA6 + 1, PA7 + 1, PB0 + 1, PB1 + 1, PC4 + 1, PC5 + 1),                           \
        ADC_PADS_OF(PF6 + 1, PF7 + 1, PF8 + 1, PF9 + 1, PF10 + 1, PF3 + 1, PF4 + 1, PF5 + 1)

#include "soc.c"
