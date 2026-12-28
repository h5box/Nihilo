/* f103.c - STM32F103C8: what this chip has. Addresses from RM0008 Rev 9 table 1, interrupts from table 53, clock
 * enables from chapter 6.3. The files of soc/ hold the rest, soc/chip.h says how they hang together. */
#define SOC stm32f103
/* The name itself is a macro in front of this file, but not that of its functions. */
#define SOC_(function) stm32f103##function
#define SOC_DECLARE() NH_SOC_DECLARE(stm32f103)
#define PIN_VDD PIN_VDD_24 /* of three, joined on the board */

/* name, position in the vector table */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define IRQ_LIST(I) \
    I(WWDG, 0) I(PVD, 1) I(TAMPER, 2) I(RTC, 3) I(FLASH, 4) I(RCC, 5) I(EXTI0, 6) I(EXTI1, 7) I(EXTI2, 8) I(EXTI3, 9) \
    I(EXTI4, 10) I(DMA1_CHANNEL1, 11) I(DMA1_CHANNEL2, 12) I(DMA1_CHANNEL3, 13) I(DMA1_CHANNEL4, 14) \
    I(DMA1_CHANNEL5, 15) I(DMA1_CHANNEL6, 16) I(DMA1_CHANNEL7, 17) I(ADC, 18) I(USB_HP_CAN_TX, 19) \
    I(USB_LP_CAN_RX0, 20) I(CAN_RX1, 21) I(CAN_SCE, 22) I(EXTI9_5, 23) I(TIM1_BRK, 24) I(TIM1_UP, 25) \
    I(TIM1_TRG_COM, 26) I(TIM1_CC, 27) I(TIM2, 28) I(TIM3, 29) I(TIM4, 30) I(I2C1_EV, 31) I(I2C1_ER, 32) \
    I(I2C2_EV, 33) I(I2C2_ER, 34) I(SPI1, 35) I(SPI2, 36) I(USART1, 37) I(USART2, 38) I(USART3, 39) \
    I(EXTI15_10, 40) I(RTC_ALARM, 41) I(USB_WAKEUP, 42)
/* clang-format on */
enum { IRQS = 43 };

/* name, base, bytes, register that enables its clock, bit in it, kind, number among its kind. Of those that are
 * `absent` the model has nothing but the name, and says so to a program that uses one. */
#define BLOCK_LIST(B)                                                                                                  \
    B(TIM2, 0x40000000, 0x400, APB1, 0, timer_kind, 1)                                                                 \
    B(TIM3, 0x40000400, 0x400, APB1, 1, timer_kind, 2)                                                                 \
    B(TIM4, 0x40000800, 0x400, APB1, 2, timer_kind, 3)                                                                 \
    B(RTC, 0x40002800, 0x400, FREE, 0, absent, 0)                                                                      \
    B(WWDG, 0x40002c00, 0x400, APB1, 11, wwdg_kind, 0)                                                                 \
    B(IWDG, 0x40003000, 0x400, FREE, 0, iwdg_kind, 0)                                                                  \
    B(SPI2, 0x40003800, 0x400, APB1, 14, spi_kind, 1)                                                                  \
    B(USART2, 0x40004400, 0x400, APB1, 17, usart_kind, 1)                                                              \
    B(USART3, 0x40004800, 0x400, APB1, 18, usart_kind, 2)                                                              \
    B(I2C1, 0x40005400, 0x400, APB1, 21, i2c_kind, 0)                                                                  \
    B(I2C2, 0x40005800, 0x400, APB1, 22, i2c_kind, 1)                                                                  \
    B(USB, 0x40005c00, 0x800, APB1, 23, absent, 0)                                                                     \
    B(CAN, 0x40006400, 0x400, APB1, 25, absent, 0)                                                                     \
    B(BKP, 0x40006c00, 0x400, APB1, 27, absent, 0)                                                                     \
    B(PWR, 0x40007000, 0x400, APB1, 28, pwr_kind, 0)                                                                   \
    B(AFIO, 0x40010000, 0x400, APB2, 0, afio_kind, 0)                                                                  \
    B(EXTI, 0x40010400, 0x400, FREE, 0, exti_kind, 0)                                                                  \
    B(GPIOA, 0x40010800, 0x400, APB2, 2, gpio_kind, 0)                                                                 \
    B(GPIOB, 0x40010c00, 0x400, APB2, 3, gpio_kind, 1)                                                                 \
    B(GPIOC, 0x40011000, 0x400, APB2, 4, gpio_kind, 2)                                                                 \
    B(GPIOD, 0x40011400, 0x400, APB2, 5, gpio_kind, 3)                                                                 \
    B(GPIOE, 0x40011800, 0x400, APB2, 6, gpio_kind, 4)                                                                 \
    B(ADC1, 0x40012400, 0x400, APB2, 9, adc_kind, 0)                                                                   \
    B(ADC2, 0x40012800, 0x400, APB2, 10, adc_kind, 1)                                                                  \
    B(TIM1, 0x40012c00, 0x400, APB2, 11, timer_kind, 0)                                                                \
    B(SPI1, 0x40013000, 0x400, APB2, 12, spi_kind, 0)                                                                  \
    B(USART1, 0x40013800, 0x400, APB2, 14, usart_kind, 0)                                                              \
    B(DMA1, 0x40020000, 0x400, AHB, 0, dma_kind, 0)                                                                    \
    B(RCC, 0x40021000, 0x400, FREE, 0, rcc_kind, 0)                                                                    \
    B(FLASH, 0x40022000, 0x400, FREE, 0, flash_kind, 0)                                                                \
    B(CRC, 0x40023000, 0x400, AHB, 6, crc_kind, 0)                                                                     \
    B(DBGMCU, 0xe0042000, 0x400, FREE, 0, debug_kind, 0)

/* name, channels, those with a complementary output, 32 bits, counts down and centred, can be a slave, its interrupts
 * for breaks, updates, triggers and channels, its first request for DMA */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define TIMER_LIST(T) \
    T(TIM1, 4, 3, false, true, true, TIM1_BRK, TIM1_UP, TIM1_TRG_COM, TIM1_CC, REQ_TIM1_UP) \
    T(TIM2, 4, 0, false, true, true, TIM2, TIM2, TIM2, TIM2, REQ_TIM2_UP) \
    T(TIM3, 4, 0, false, true, true, TIM3, TIM3, TIM3, TIM3, REQ_TIM3_UP) \
    T(TIM4, 4, 0, false, true, true, TIM4, TIM4, TIM4, TIM4, REQ_TIM4_UP)
/* clang-format on */

/* The pads of the channels, the same for both converters: DS table 5 */
#define ADC_PADS_OF_EACH                                                                                               \
    {                                                                                                                  \
        PA0 + 1, PA1 + 1, PA2 + 1, PA3 + 1, PA4 + 1, PA5 + 1, PA6 + 1, PA7 + 1, PB0 + 1, PB1 + 1, PC0 + 1, PC1 + 1,    \
            PC2 + 1, PC3 + 1, PC4 + 1, PC5 + 1                                                                         \
    }
#define ADC_PADS ADC_PADS_OF_EACH, ADC_PADS_OF_EACH

#include "soc.c"
