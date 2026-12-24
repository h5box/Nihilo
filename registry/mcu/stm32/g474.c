/* g474.c - STM32G474RB: what this chip has, for the model that all STM32 share. Sizes and addresses
 * from RM0440 table 3, interrupts from table 100, clock enables from chapter 7.4, DS is DS12288 Rev 6.
 * Its flash has two banks with a gap between them (RM table 7); the second one is not modelled. */
#define SOC stm32g474
#define CHIP_IS_BIG /* a chip of category 3, RM 1.5 */
/* The name itself is a macro in front of this file, but not that of its functions. */
#define SOC_(function) stm32g474##function
#define SOC_DECLARE() NH_SOC_DECLARE(stm32g474)
#define CHIP_NAME "STM32G474"
#define PADS_FILE "pads_g474.h"
#define PIN_VDD PIN_VDD_16 /* of four, joined on the board */

enum { SRAM1_BYTES = 0x14000, SRAM2_BYTES = 0x4000, CCM_BYTES = 0x8000, FLASH_BYTES = 0x10000, FLASH_PAGE = 2048 };
enum { FLASH_BANKS = 2, FLASH_KIB = 128 }; /* of which FLASH_BYTES are the first bank */
enum { ADCS = 5, TIMERS = 12, OPAMPS = 6, COMPARATORS = 7, DACS = 4, DMA_CHANNELS = 8 };

/* name, position in the vector table */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define IRQ_LIST(I) \
    I(WWDG, 0) I(PVD_PVM, 1) I(RTC_TAMP, 2) I(RTC_WKUP, 3) I(FLASH, 4) I(RCC, 5) I(EXTI0, 6) I(EXTI1, 7) \
    I(EXTI2, 8) I(EXTI3, 9) I(EXTI4, 10) I(DMA1_CH1, 11) I(DMA1_CH2, 12) I(DMA1_CH3, 13) I(DMA1_CH4, 14) \
    I(DMA1_CH5, 15) I(DMA1_CH6, 16) I(DMA1_CH7, 17) I(ADC1_2, 18) I(USB_HP, 19) I(USB_LP, 20) I(FDCAN1_IT0, 21) \
    I(FDCAN1_IT1, 22) I(EXTI9_5, 23) I(TIM1_BRK_TIM15, 24) I(TIM1_UP_TIM16, 25) I(TIM1_TRG_COM_TIM17, 26) \
    I(TIM1_CC, 27) I(TIM2, 28) I(TIM3, 29) I(TIM4, 30) I(I2C1_EV, 31) I(I2C1_ER, 32) I(I2C2_EV, 33) \
    I(I2C2_ER, 34) I(SPI1, 35) I(SPI2, 36) I(USART1, 37) I(USART2, 38) I(USART3, 39) I(EXTI15_10, 40) \
    I(RTC_ALARM, 41) I(USB_WAKEUP, 42) I(TIM8_BRK, 43) I(TIM8_UP, 44) I(TIM8_TRG_COM, 45) I(TIM8_CC, 46) \
    I(ADC3, 47) I(FMC, 48) I(LPTIM1, 49) I(TIM5, 50) I(SPI3, 51) I(UART4, 52) I(UART5, 53) I(TIM6_DAC, 54) \
    I(TIM7, 55) I(DMA2_CH1, 56) I(DMA2_CH2, 57) I(DMA2_CH3, 58) I(DMA2_CH4, 59) I(DMA2_CH5, 60) I(ADC4, 61) \
    I(ADC5, 62) I(UCPD1, 63) I(COMP1_2_3, 64) I(COMP4_5_6, 65) I(COMP7, 66) I(HRTIM_MASTER, 67) I(HRTIM_A, 68) \
    I(HRTIM_B, 69) I(HRTIM_C, 70) I(HRTIM_D, 71) I(HRTIM_E, 72) I(HRTIM_FAULT, 73) I(HRTIM_F, 74) I(CRS, 75) \
    I(SAI1, 76) I(TIM20_BRK, 77) I(TIM20_UP, 78) I(TIM20_TRG_COM, 79) I(TIM20_CC, 80) I(FPU, 81) I(I2C4_EV, 82) \
    I(I2C4_ER, 83) I(SPI4, 84) I(FDCAN2_IT0, 86) I(FDCAN2_IT1, 87) I(FDCAN3_IT0, 88) I(FDCAN3_IT1, 89) \
    I(RNG, 90) I(LPUART1, 91) I(I2C3_EV, 92) I(I2C3_ER, 93) I(DMAMUX_OVR, 94) I(QUADSPI, 95) I(DMA1_CH8, 96) \
    I(DMA2_CH6, 97) I(DMA2_CH7, 98) I(DMA2_CH8, 99) I(CORDIC, 100) I(FMAC, 101)
/* clang-format on */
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
    B(DMA1, 0x40020000, 0x400, AHB1, 0, dma_kind, 0)                                                                   \
    B(DMA2, 0x40020400, 0x400, AHB1, 1, dma_kind, 1)                                                                   \
    B(DMAMUX1, 0x40020800, 0x400, AHB1, 2, mux_kind, 0)                                                                \
    B(TIM1, 0x40012c00, 0x400, APB2, 11, timer_kind, 0)                                                                \
    B(TIM8, 0x40013400, 0x400, APB2, 13, timer_kind, 1)                                                                \
    B(TIM2, 0x40000000, 0x400, APB1, 0, timer_kind, 2)                                                                 \
    B(TIM3, 0x40000400, 0x400, APB1, 1, timer_kind, 3)                                                                 \
    B(TIM4, 0x40000800, 0x400, APB1, 2, timer_kind, 4)                                                                 \
    B(TIM6, 0x40001000, 0x400, APB1, 4, timer_kind, 5)                                                                 \
    B(TIM7, 0x40001400, 0x400, APB1, 5, timer_kind, 6)                                                                 \
    B(TIM15, 0x40014000, 0x400, APB2, 16, timer_kind, 7)                                                               \
    B(TIM16, 0x40014400, 0x400, APB2, 17, timer_kind, 8)                                                               \
    B(TIM17, 0x40014800, 0x400, APB2, 18, timer_kind, 9)                                                               \
    B(TIM5, 0x40000c00, 0x400, APB1, 3, timer_kind, 10)                                                                \
    B(TIM20, 0x40015000, 0x400, APB2, 20, timer_kind, 11)                                                              \
    B(ADC1, 0x50000000, 0x100, AHB2, 13, adc_kind, 0)                                                                  \
    B(ADC2, 0x50000100, 0x100, AHB2, 13, adc_kind, 1)                                                                  \
    B(ADC3, 0x50000400, 0x100, AHB2, 14, adc_kind, 2)                                                                  \
    B(ADC4, 0x50000500, 0x100, AHB2, 14, adc_kind, 3)                                                                  \
    B(ADC5, 0x50000600, 0x100, AHB2, 14, adc_kind, 4)                                                                  \
    B(ADC12, 0x50000300, 0x100, AHB2, 13, adc_common_kind, 0)                                                          \
    B(ADC345, 0x50000700, 0x100, AHB2, 14, adc_common_kind, 1)                                                         \
    B(DAC1, 0x50000800, 0x400, AHB2, 16, absent, 0)                                                                    \
    B(DAC3, 0x50001000, 0x400, AHB2, 18, absent, 1)                                                                    \
    B(DAC2, 0x50000c00, 0x400, AHB2, 17, absent, 2)                                                                    \
    B(DAC4, 0x50001400, 0x400, AHB2, 19, absent, 3)                                                                    \
    B(HRTIM1, 0x40016800, 0x1000, APB2, 26, absent, 0)                                                                 \
    B(SPI4, 0x40013c00, 0x400, APB2, 15, absent, 0)                                                                    \
    B(I2C4, 0x40008400, 0x400, APB1_2, 1, absent, 0)                                                                   \
    B(FDCAN2, 0x40006800, 0x400, APB1, 25, absent, 0)                                                                  \
    B(FDCAN3, 0x40006c00, 0x400, APB1, 25, absent, 0)                                                                  \
    B(FDCANRAM2, 0x4000a800, 0x800, APB1, 25, absent, 0)                                                               \
    B(COMP, 0x40010200, 0x100, APB2, 0, absent, 0)                                                                     \
    B(OPAMP, 0x40010300, 0x100, APB2, 0, absent, 0)                                                                    \
    B(CORDIC, 0x40020c00, 0x400, AHB1, 3, cordic_kind, 0)                                                              \
    B(FMAC, 0x40021400, 0x400, AHB1, 4, absent, 0)                                                                     \
    B(CRC, 0x40023000, 0x400, AHB1, 12, absent, 0)                                                                     \
    B(RNG, 0x50060800, 0x400, AHB2, 26, absent, 0)                                                                     \
    B(LPTIM1, 0x40007c00, 0x400, APB1, 31, absent, 0)                                                                  \
    B(SAI1, 0x40015400, 0x400, APB2, 21, absent, 0)                                                                    \
    B(UCPD1, 0x4000a000, 0x400, APB1_2, 8, absent, 0)                                                                  \
    B(CRS, 0x40002000, 0x400, APB1, 8, absent, 0)                                                                      \
    B(TAMP, 0x40002400, 0x400, APB1, 10, absent, 0)                                                                    \
    B(RTC, 0x40002800, 0x400, APB1, 10, absent, 0)

/* name, channels, of these with a complementary output, breaks, bits of RCR, 32 bits, centre-aligned mode,
 * slave modes; interrupts for a break, an update, a trigger, a compare; DMA requests of its channel 1,
 * of an update, a trigger, a commutation, 0 for none. Numbered from 0. RM tables 278, 293 and 305. */
#define TIMER_LIST(T)                                                                                                  \
    T(TIM1, 4, 4, 2, 16, false, true, true, TIM1_BRK_TIM15, TIM1_UP_TIM16, TIM1_TRG_COM_TIM17, TIM1_CC, DMA_TIM1_CH1,  \
      DMA_TIM1_UP, DMA_TIM1_TRIG, DMA_TIM1_COM)                                                                        \
    T(TIM8, 4, 4, 2, 16, false, true, true, TIM8_BRK, TIM8_UP, TIM8_TRG_COM, TIM8_CC, DMA_TIM8_CH1, DMA_TIM8_UP,       \
      DMA_TIM8_TRIG, DMA_TIM8_COM)                                                                                     \
    T(TIM2, 4, 0, 0, 0, true, true, true, TIM2, TIM2, TIM2, TIM2, DMA_TIM2_CH1, DMA_TIM2_UP, 0, 0)                     \
    T(TIM3, 4, 0, 0, 0, false, true, true, TIM3, TIM3, TIM3, TIM3, DMA_TIM3_CH1, DMA_TIM3_UP, DMA_TIM3_TRIG, 0)        \
    T(TIM4, 4, 0, 0, 0, false, true, true, TIM4, TIM4, TIM4, TIM4, DMA_TIM4_CH1, DMA_TIM4_UP, 0, 0)                    \
    T(TIM6, 0, 0, 0, 0, false, false, false, TIM6_DAC, TIM6_DAC, TIM6_DAC, TIM6_DAC, 0, DMA_TIM6_UP, 0, 0)             \
    T(TIM7, 0, 0, 0, 0, false, false, false, TIM7, TIM7, TIM7, TIM7, 0, DMA_TIM7_UP, 0, 0)                             \
    T(TIM15, 2, 1, 1, 8, false, false, true, TIM1_BRK_TIM15, TIM1_BRK_TIM15, TIM1_BRK_TIM15, TIM1_BRK_TIM15,           \
      DMA_TIM15_CH1, DMA_TIM15_UP, DMA_TIM15_TRIG, DMA_TIM15_COM)                                                      \
    T(TIM16, 1, 1, 1, 8, false, false, false, TIM1_UP_TIM16, TIM1_UP_TIM16, TIM1_UP_TIM16, TIM1_UP_TIM16,              \
      DMA_TIM16_CH1, DMA_TIM16_UP, 0, 0)                                                                               \
    T(TIM17, 1, 1, 1, 8, false, false, false, TIM1_TRG_COM_TIM17, TIM1_TRG_COM_TIM17, TIM1_TRG_COM_TIM17,              \
      TIM1_TRG_COM_TIM17, DMA_TIM17_CH1, DMA_TIM17_UP, 0, 0)                                                           \
    T(TIM5, 4, 0, 0, 0, true, true, true, TIM5, TIM5, TIM5, TIM5, DMA_TIM5_CH1, DMA_TIM5_UP, DMA_TIM5_TRIG, 0)         \
    T(TIM20, 4, 4, 2, 16, false, true, true, TIM20_BRK, TIM20_UP, TIM20_TRG_COM, TIM20_CC, DMA_TIM20_CH1,              \
      DMA_TIM20_UP, DMA_TIM20_TRIG, DMA_TIM20_COM)
/* The same timers, and the converters, as alarms */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define CHIP_TIMERS(W) \
    W(TIM, timer_due, 0) W(TIM8, timer_due, 1) W(TIM2, timer_due, 2) W(TIM3, timer_due, 3) W(TIM4, timer_due, 4) \
    W(TIM6, timer_due, 5) W(TIM7, timer_due, 6) W(TIM15, timer_due, 7) W(TIM16, timer_due, 8) \
    W(TIM17, timer_due, 9) W(TIM5, timer_due, 10) W(TIM20, timer_due, 11)
/* clang-format on */
#define CHIP_ADCS(W) W(ADC1, adc_due, 0) W(ADC2, adc_due, 1) W(ADC3, adc_due, 2) W(ADC4, adc_due, 3) W(ADC5, adc_due, 4)

/* Pads + 1 at the channels of the converters, DS table 12 */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define ADC_PADS \
    {[1] = PA0 + 1, PA1 + 1, PA2 + 1, PA3 + 1, PB14 + 1, PC0 + 1, PC1 + 1, PC2 + 1, PC3 + 1, PF0 + 1, PB12 + 1, \
     PB1 + 1, 0, PB11 + 1, PB0 + 1}, \
    {[1] = PA0 + 1, PA1 + 1, PA6 + 1, PA7 + 1, PC4 + 1, PC0 + 1, PC1 + 1, PC2 + 1, PC3 + 1, PF1 + 1, PC5 + 1, \
     PB2 + 1, PA5 + 1, PB11 + 1, PB15 + 1, 0, PA4 + 1}, \
    {[1] = PB1 + 1, [5] = PB13 + 1, [12] = PB0 + 1}, \
    {[3] = PB12 + 1, PB14 + 1, PB15 + 1}, \
    {[1] = PA8 + 1, PA9 + 1}
/* clang-format on */
#define adc_irq(n) ((n) < 2 ? IRQ_ADC1_2 : (n) == 2 ? IRQ_ADC3 : IRQ_ADC4 + (n) - 3)
#define adc_request(n) ((n) ? DMA_ADC2 + (n) - 1 : DMA_ADC1)
/* Channel k of a DMA controller, whose first has the interrupt `first`: the last ones lie apart. */
#define dma_irq(first, k)                                                                                              \
    ((first) == IRQ_DMA2_CH1 ? (k) < 5 ? (first) + (k) : IRQ_DMA2_CH6 + (k) - 5                                        \
     : (k) < 7               ? (first) + (k)                                                                           \
                             : IRQ_DMA1_CH8)
#define REQUESTS_FILE "requests_g4.h"

#include "soc.c"
