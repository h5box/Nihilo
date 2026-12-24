/* g431.c - STM32G431: what this chip has, for the model that all STM32 share. Sizes and addresses
 * from RM0440 table 3, interrupts from table 100, clock enables from chapter 7.4. */
#define SOC stm32g431
#define CHIP_NAME "STM32G431"
#define PADS_FILE "pads_g431.h"

enum { SRAM1_BYTES = 0x4000, SRAM2_BYTES = 0x1800, CCM_BYTES = 0x2800, FLASH_BYTES = 0x20000, FLASH_PAGE = 2048 };
enum { ADCS = 2, TIMERS = 10, OPAMPS = 3, COMPARATORS = 4, DACS = 2, DMA_CHANNELS = 6 };

/* name, position in the vector table */
#define IRQ_LIST(I)                                                                                                    \
    I(WWDG, 0)                                                                                                         \
    I(PVD_PVM, 1) I(RTC_TAMP, 2) I(RTC_WKUP, 3) I(FLASH, 4) I(RCC, 5) I(EXTI0, 6) I(EXTI1, 7) I(EXTI2, 8) I(EXTI3, 9)  \
        I(EXTI4, 10) I(DMA1_CH1, 11) I(DMA1_CH2, 12) I(DMA1_CH3, 13) I(DMA1_CH4, 14) I(DMA1_CH5, 15) I(DMA1_CH6, 16)   \
            I(ADC1_2, 18) I(USB_HP, 19) I(USB_LP, 20) I(FDCAN1_IT0, 21) I(FDCAN1_IT1, 22) I(EXTI9_5, 23)               \
                I(TIM1_BRK_TIM15, 24) I(TIM1_UP_TIM16, 25) I(TIM1_TRG_COM_TIM17, 26) I(TIM1_CC, 27) I(TIM2, 28)        \
                    I(TIM3, 29) I(TIM4, 30) I(I2C1_EV, 31) I(I2C1_ER, 32) I(I2C2_EV, 33) I(I2C2_ER, 34) I(SPI1, 35)    \
                        I(SPI2, 36) I(USART1, 37) I(USART2, 38) I(USART3, 39) I(EXTI15_10, 40) I(RTC_ALARM, 41)        \
                            I(USB_WAKEUP, 42) I(TIM8_BRK, 43) I(TIM8_UP, 44) I(TIM8_TRG_COM, 45) I(TIM8_CC, 46)        \
                                I(LPTIM1, 49) I(SPI3, 51) I(UART4, 52) I(TIM6_DAC, 54) I(TIM7, 55) I(DMA2_CH1, 56)     \
                                    I(DMA2_CH2, 57) I(DMA2_CH3, 58) I(DMA2_CH4, 59) I(DMA2_CH5, 60) I(UCPD1, 63)       \
                                        I(COMP1_2_3, 64) I(COMP4, 65) I(CRS, 75) I(SAI1, 76) I(FPU, 81) I(RNG, 90)     \
                                            I(LPUART1, 91) I(I2C3_EV, 92) I(I2C3_ER, 93) I(DMAMUX_OVR, 94)             \
                                                I(DMA2_CH6, 97) I(CORDIC, 100) I(FMAC, 101)
enum { IRQS = 102 };

/* name, base, bytes, register that enables its clock, bit in it, kind, number among its kind. The
 * blocks of soc/comms.h follow these. */
#define MOTOR_BLOCKS(B)                                                                                                \
    B(GPIOA, 0x48000000, 0x400, AHB2, 0, gpio_kind, 0)                                                                 \
    B(GPIOB, 0x48000400, 0x400, AHB2, 1, gpio_kind, 1)                                                                 \
    B(GPIOC, 0x48000800, 0x400, AHB2, 2, gpio_kind, 2)                                                                 \
    B(GPIOD, 0x48000c00, 0x400, AHB2, 3, gpio_kind, 3)                                                                 \
    B(GPIOE, 0x48001000, 0x400, AHB2, 4, gpio_kind, 4)                                                                 \
    B(GPIOF, 0x48001400, 0x400, AHB2, 5, gpio_kind, 5)                                                                 \
    B(GPIOG, 0x48001800, 0x400, AHB2, 6, gpio_kind, 6)                                                                 \
    B(RCC, 0x40021000, 0x400, FREE, 0, rcc_kind, 0)                                                                    \
    B(PWR, 0x40007000, 0x400, APB1, 28, pwr_kind, 0)                                                                   \
    B(FLASH, 0x40022000, 0x400, AHB1, 8, flash_kind, 0)                                                                \
    B(SYSCFG, 0x40010000, 0x100, APB2, 0, syscfg_kind, 0)                                                              \
    B(EXTI, 0x40010400, 0x400, FREE, 0, exti_kind, 0)                                                                  \
    B(DMA1, 0x40020000, 0x400, AHB1, 0, absent, 0)                                                                     \
    B(DMA2, 0x40020400, 0x400, AHB1, 1, absent, 1)                                                                     \
    B(DMAMUX1, 0x40020800, 0x400, AHB1, 2, absent, 0)                                                                  \
    B(TIM1, 0x40012c00, 0x400, APB2, 11, absent, 0)                                                                    \
    B(TIM8, 0x40013400, 0x400, APB2, 13, absent, 1)                                                                    \
    B(TIM2, 0x40000000, 0x400, APB1, 0, absent, 2)                                                                     \
    B(TIM3, 0x40000400, 0x400, APB1, 1, absent, 3)                                                                     \
    B(TIM4, 0x40000800, 0x400, APB1, 2, absent, 4)                                                                     \
    B(TIM6, 0x40001000, 0x400, APB1, 4, absent, 5)                                                                     \
    B(TIM7, 0x40001400, 0x400, APB1, 5, absent, 6)                                                                     \
    B(TIM15, 0x40014000, 0x400, APB2, 16, absent, 7)                                                                   \
    B(TIM16, 0x40014400, 0x400, APB2, 17, absent, 8)                                                                   \
    B(TIM17, 0x40014800, 0x400, APB2, 18, absent, 9)                                                                   \
    B(ADC1, 0x50000000, 0x100, AHB2, 13, absent, 0)                                                                    \
    B(ADC2, 0x50000100, 0x100, AHB2, 13, absent, 1)                                                                    \
    B(ADC12, 0x50000300, 0x100, AHB2, 13, absent, 0)                                                                   \
    B(DAC1, 0x50000800, 0x400, AHB2, 16, absent, 0)                                                                    \
    B(DAC3, 0x50001000, 0x400, AHB2, 18, absent, 1)                                                                    \
    B(COMP, 0x40010200, 0x100, APB2, 0, absent, 0)                                                                     \
    B(OPAMP, 0x40010300, 0x100, APB2, 0, absent, 0)                                                                    \
    B(CORDIC, 0x40020c00, 0x400, AHB1, 3, absent, 0)                                                                   \
    B(FMAC, 0x40021400, 0x400, AHB1, 4, absent, 0)                                                                     \
    B(CRC, 0x40023000, 0x400, AHB1, 12, absent, 0)                                                                     \
    B(RNG, 0x50060800, 0x400, AHB2, 26, absent, 0)                                                                     \
    B(LPTIM1, 0x40007c00, 0x400, APB1, 31, absent, 0)                                                                  \
    B(SAI1, 0x40015400, 0x400, APB2, 21, absent, 0)                                                                    \
    B(UCPD1, 0x4000a000, 0x400, APB1_2, 8, absent, 0)                                                                  \
    B(CRS, 0x40002000, 0x400, APB1, 8, absent, 0)                                                                      \
    B(TAMP, 0x40002400, 0x400, APB1, 10, absent, 0)                                                                    \
    B(RTC, 0x40002800, 0x400, APB1, 10, absent, 0)

#include "soc.c"
