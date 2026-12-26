/* g031.c - STM32G031: what this chip has, for the model that all STM32 share. Sizes and addresses
 * from RM0444 table 5, interrupts from table 61, clock enables from chapter 5.4. */
#define CHIP_IS_G0
#define SOC stm32g031
/* The name itself is a macro in front of this file, but not that of its functions. */
#define SOC_(function) stm32g031##function
#define SOC_DECLARE() NH_SOC_DECLARE(stm32g031)
#define CHIP_NAME "STM32G031"
#define CORE NH_CORTEX_M0PLUS
#define DEVICE_ID (0x1003u << 16 | 0x6466) /* revision Y, the last of table 265; bits 15 to 12 read 6 */
#define PRIORITY_BITS 2
#define PADS_FILE "pads_g031.h"
#define NRST PF2
/* One pin is all of the supplies (DS12992 table 12). */
#define PIN_VREF PIN_VDD
#define PIN_VDDA PIN_VDD
#define PIN_VBAT PIN_VDD

enum { SRAM1_BYTES = 0x2000, SRAM2_BYTES = 0, CCM_BYTES = 0, FLASH_BYTES = 0x10000, FLASH_PAGE = 2048 };
enum { FLASH_BANKS = 1, FLASH_KIB = 64, HAS_BOOST = 0, CHIP_PORTS = 6 };
enum { ADCS = 1, TIMERS = 6, COMPARATORS = 0, DMAS = 1, DMA_CHANNELS = 5 };

/* name, position in the vector table */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define IRQ_LIST(I) \
    I(WWDG, 0) I(PVD, 1) I(RTC_TAMP, 2) I(FLASH, 3) I(RCC, 4) I(EXTI0_1, 5) I(EXTI2_3, 6) I(EXTI4_15, 7) \
    I(DMA1_CH1, 9) I(DMA1_CH2_3, 10) I(DMA1_CH4_5, 11) I(ADC1, 12) I(TIM1_BRK_UP_TRG_COM, 13) I(TIM1_CC, 14) \
    I(TIM2, 15) I(TIM3, 16) I(LPTIM1, 17) I(LPTIM2, 18) I(TIM14, 19) I(TIM16, 21) I(TIM17, 22) I(I2C1, 23) \
    I(I2C2, 24) I(SPI1, 25) I(SPI2, 26) I(USART1, 27) I(USART2, 28) I(LPUART1, 29)
/* clang-format on */
enum { IRQS = 32 };

/* name, base, bytes, register that enables its clock, bit in it, kind, number among its kind. The
 * blocks of soc/comms.h follow these. */
#define MOTOR_BLOCKS(B)                                                                                                \
    B(GPIOA, 0x50000000, 0x400, IOP, 0, gpio_kind, 0)                                                                  \
    B(GPIOB, 0x50000400, 0x400, IOP, 1, gpio_kind, 1)                                                                  \
    B(GPIOC, 0x50000800, 0x400, IOP, 2, gpio_kind, 2)                                                                  \
    B(GPIOD, 0x50000c00, 0x400, IOP, 3, gpio_kind, 3)                                                                  \
    B(GPIOF, 0x50001400, 0x400, IOP, 5, gpio_kind, 5)                                                                  \
    B(RCC, 0x40021000, 0x400, FREE, 0, rcc_kind, 0)                                                                    \
    B(PWR, 0x40007000, 0x400, APB1, 28, pwr_kind, 0)                                                                   \
    B(FLASH, 0x40022000, 0x400, AHB1, 8, flash_kind, 0)                                                                \
    B(SYSCFG, 0x40010000, 0x200, APB2, 0, syscfg_kind, 0)                                                              \
    B(EXTI, 0x40021800, 0x400, FREE, 0, exti_kind, 0)                                                                  \
    B(DMA1, 0x40020000, 0x400, AHB1, 0, dma_kind, 0)                                                                   \
    B(DMAMUX1, 0x40020800, 0x400, AHB1, 0, mux_kind, 0)                                                                \
    B(TIM1, 0x40012c00, 0x400, APB2, 11, timer_kind, 0)                                                                \
    B(TIM2, 0x40000000, 0x400, APB1, 0, timer_kind, 1)                                                                 \
    B(TIM3, 0x40000400, 0x400, APB1, 1, timer_kind, 2)                                                                 \
    B(TIM14, 0x40002000, 0x400, APB2, 15, timer_kind, 3)                                                               \
    B(TIM16, 0x40014400, 0x400, APB2, 17, timer_kind, 4)                                                               \
    B(TIM17, 0x40014800, 0x400, APB2, 18, timer_kind, 5)                                                               \
    B(ADC1, 0x40012400, 0x400, APB2, 20, adc_kind, 0)                                                                  \
    B(CRC, 0x40023000, 0x400, AHB1, 12, crc_kind, 0)                                                                     \
    B(LPTIM1, 0x40007c00, 0x400, APB1, 31, absent, 0)                                                                  \
    B(LPTIM2, 0x40009400, 0x400, APB1, 30, absent, 0)                                                                  \
    B(TAMP, 0x4000b000, 0x400, APB1, 10, absent, 0)                                                                    \
    B(RTC, 0x40002800, 0x400, APB1, 10, rtc_kind, 0)                                                                   \
    B(DBG, 0x40015800, 0x400, APB1, 27, debug_kind, 0)

/* name, channels, of these with a complementary output, breaks, bits of RCR, 32 bits, centre-aligned mode,
 * slave modes; interrupts for a break, an update, a trigger, a compare; DMA requests of its channel 1,
 * of an update, a trigger, a commutation, 0 for none. Numbered from 0. RM0444 table 86. */
#define TIMER_LIST(T)                                                                                                  \
    T(TIM1, 4, 3, 2, 16, false, true, true, TIM1_BRK_UP_TRG_COM, TIM1_BRK_UP_TRG_COM, TIM1_BRK_UP_TRG_COM, TIM1_CC,    \
      DMA_TIM1_CH1, DMA_TIM1_UP, DMA_TIM1_TRIG, DMA_TIM1_TRIG)                                                         \
    T(TIM2, 4, 0, 0, 0, true, true, true, TIM2, TIM2, TIM2, TIM2, DMA_TIM2_CH1, DMA_TIM2_UP, DMA_TIM2_TRIG, 0)         \
    T(TIM3, 4, 0, 0, 0, false, true, true, TIM3, TIM3, TIM3, TIM3, DMA_TIM3_CH1, DMA_TIM3_UP, DMA_TIM3_TRIG, 0)        \
    T(TIM14, 1, 0, 0, 0, false, false, false, TIM14, TIM14, TIM14, TIM14, 0, 0, 0, 0)                                  \
    T(TIM16, 1, 1, 1, 8, false, false, false, TIM16, TIM16, TIM16, TIM16, DMA_TIM16_CH1, DMA_TIM16_UP, 0,              \
      DMA_TIM16_COM)                                                                                                   \
    T(TIM17, 1, 1, 1, 8, false, false, false, TIM17, TIM17, TIM17, TIM17, DMA_TIM17_CH1, DMA_TIM17_UP, 0, DMA_TIM17_COM)
/* The same timers, and the converter, as alarms */
/* The program for layouts finds another one for such a list each time. */
/* clang-format off */
#define CHIP_TIMERS(W) \
    W(TIM, timer_due, 0) W(TIM2, timer_due, 1) W(TIM3, timer_due, 2) W(TIM14, timer_due, 3) W(TIM16, timer_due, 4) \
    W(TIM17, timer_due, 5)
#define CHIP_ADCS(W) W(ADC1, adc_due, 0)
#define CHIP_OTHERS(W) W(ADC_SELECTED, adc_selected, 0)

/* Pads + 1 at the channels of the converter, DS12992 table 12 */
#define ADC_PADS \
    PA0 + 1, PA1 + 1, PA2 + 1, PA3 + 1, PA4 + 1, PA5 + 1, PA6 + 1, PA7 + 1, PB0 + 1, PB1 + 1, PB2 + 1, PB7 + 1, \
    0, 0, 0, PA11 + 1, PA12 + 1
/* clang-format on */
/* The interrupts of channel k of the DMA controller */
#define dma_irq(unit, k) ((k) == 0 ? IRQ_DMA1_CH1 : (k) < 3 ? IRQ_DMA1_CH2_3 : IRQ_DMA1_CH4_5)
#define REQUESTS_FILE "requests_g0.h"

#include "soc.c"
