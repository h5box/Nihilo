/* stm32.h - what the drivers have to know of the STM32F405, and not for programs: its clocks, where its units are and
 * the numbers of its interrupts. RM is RM0090 Rev 23; its table 1 has the addresses, table 61 the interrupts. */
#ifndef STM32_H
#define STM32_H

/* HCLK, and the clocks of the two buses, which bear no more: DS8626 table 14 */
#define HERTZ 168000000u
#define APB1_HERTZ (HERTZ / 4)
#define APB2_HERTZ (HERTZ / 2)

#include "stm32_common.h"

#define RCC_ 0x40023800u
#define RCC_CR (RCC_ + 0x00)
#define RCC_PLLCFGR (RCC_ + 0x04)
#define RCC_CFGR (RCC_ + 0x08)
#define RCC_APB1RSTR (RCC_ + 0x20)
#define RCC_APB2RSTR (RCC_ + 0x24)
#define RCC_AHB1ENR (RCC_ + 0x30)
#define RCC_APB1ENR (RCC_ + 0x40)
#define RCC_APB2ENR (RCC_ + 0x44)
#define RCC_CSR (RCC_ + 0x74)
#define FLASH_ACR 0x40023c00u
#define FLASH_KEYR 0x40023c04u
#define FLASH_SR 0x40023c0cu
#define FLASH_CR 0x40023c10u

/* In RCC_AHB1ENR: all ports */
#define PORT_CLOCKS 0x1ffu
/* In GPIOx_OSPEEDR, for signals: follows 50 MHz at 40 pF and 100 MHz at 10 pF (DS8626 table 50) */
#define SIGNAL_DRIVE 2u
/* RM 5.4.1, PWR_CR: LPDS and FPDS without PDDS, the regulator and the flash in their low-power modes */
#define PWR_STOP (BIT(0) | BIT(9))
#define PWR_MODES (3u | BIT(9))

/* The line of EXTI that the wake-up timer of RTC has, RM 12.2.5 */
#define EXTI_RTC BIT(22)

/* LSI at its fastest, DS table 35 */
#define SLOW_KHZ_MAX 47

enum { IRQ_ADC = 18, IRQ_BEAT = 55 };

/* The serial ports: where a unit is, its clock and that clock's enable, and its interrupt */
#define SERIAL_PORTS(U)                                                                                                \
    U(USART1, 0x40011000, APB2_HERTZ, RCC_APB2ENR, 4, 37)                                                              \
    U(USART2, 0x40004400, APB1_HERTZ, RCC_APB1ENR, 17, 38)                                                             \
    U(USART3, 0x40004800, APB1_HERTZ, RCC_APB1ENR, 18, 39)                                                             \
    U(UART4, 0x40004c00, APB1_HERTZ, RCC_APB1ENR, 19, 52)                                                              \
    U(UART5, 0x40005000, APB1_HERTZ, RCC_APB1ENR, 20, 53)                                                              \
    U(USART6, 0x40011400, APB2_HERTZ, RCC_APB2ENR, 5, 71)

#define SPI_BUSES(U)                                                                                                   \
    U(SPI1, 0x40013000, RCC_APB2ENR, APB2_HERTZ, 12)                                                                   \
    U(SPI2, 0x40003800, RCC_APB1ENR, APB1_HERTZ, 14)                                                                   \
    U(SPI3, 0x40003c00, RCC_APB1ENR, APB1_HERTZ, 15)
#define I2C_BUSES(U) U(I2C1, 0x40005400, 21) U(I2C2, 0x40005800, 22) U(I2C3, 0x40005c00, 23)
/* Half the clock of its bus is the most that a port makes, and no more than DS8626 table 55 allows. */
#define SPI_HERTZ_MAX APB2_HERTZ

/* The timers: address, whether on APB2 and with a break input, bit of its clock and of its reset. RM 7.2: a timer
 * runs twice as fast as its bus. */
#define TIMERS(T)                                                                                                      \
    T(TIM1, 0x40010000, 1, 1, 0)                                                                                       \
    T(TIM2, 0x40000000, 0, 0, 0)                                                                                       \
    T(TIM3, 0x40000400, 0, 0, 1)                                                                                       \
    T(TIM4, 0x40000800, 0, 0, 2)                                                                                       \
    T(TIM5, 0x40000c00, 0, 0, 3)                                                                                       \
    T(TIM7, 0x40001400, 0, 0, 5)                                                                                       \
    T(TIM8, 0x40010400, 1, 1, 1)                                                                                       \
    T(TIM9, 0x40014000, 1, 0, 16)                                                                                      \
    T(TIM10, 0x40014400, 1, 0, 17)                                                                                     \
    T(TIM11, 0x40014800, 1, 0, 18)                                                                                     \
    T(TIM12, 0x40001800, 0, 0, 6)                                                                                      \
    T(TIM13, 0x40001c00, 0, 0, 7)                                                                                      \
    T(TIM14, 0x40002000, 0, 0, 8)
#define TIMER_HERTZ(fast_bus) (2 * ((fast_bus) ? APB2_HERTZ : APB1_HERTZ))
/* That of hal_timer.h, and those with 32 bits */
#define BEAT 0x40001400u
enum { HAL_BEAT = HAL_TIM7 };
#define BEAT_IRQHandler TIM7_IRQHandler
#define IS_WIDE(timer) ((timer) == HAL_TIM2 || (timer) == HAL_TIM5)

/* ------------------------------------------------------------- converters */

#define ADC1 0x40012000u
#define ADC2 0x40012100u
#define ADC3 0x40012200u
#define ADC_CLOCKS (7 * BIT(8)) /* in RCC_APB2ENR */
#define ADC_SR(adc) ((adc) + 0x00)
#define EOC BIT(1)
#define JEOC BIT(2)
#define ADC_CR1(adc) ((adc) + 0x04)
#define JEOCIE BIT(7)
#define SCAN BIT(8)
#define ADC_CR2(adc) ((adc) + 0x08)
#define ADON BIT(0)
#define SWSTART BIT(30)
#define ADC_SMPR(adc, channel) ((adc) + ((channel) < 10 ? 0x10 : 0x0c))
#define ADC_SQR3(adc) ((adc) + 0x34)
#define ADC_JSQR(adc) ((adc) + 0x38)
#define ADC_JDR(adc, rank) ((adc) + 0x38 + 4 * (rank)) /* from 1 */
#define ADC_DR(adc) ((adc) + 0x4c)
#define ADC_CCR 0x40012304u
#define TSVREFE BIT(23)

/* Their clock is that of APB2 divided by 4, 21 MHz: divided by 2 it would be more than the 36 MHz that they
 * bear (DS table 67). A conversion to 12 bits lasts 12 of these cycles behind the sampling time (RM 13.5). */
#define ADC_DIVIDER (4 * HERTZ / APB2_HERTZ)
/* Codes of sampling times, RM 13.13.4 */
enum { SAMPLE_15 = 1, SAMPLE_28 = 2, SAMPLE_480 = 7 };
#define ADC_CURRENT_CYCLES ((15 + 12) * ADC_DIVIDER)
#define ADC_INPUT_CYCLES ((28 + 12) * ADC_DIVIDER)
/* DS table 67, tlat: what passes before a trigger is heard */
#define ADC_LATENCY_CYCLES (3 * ADC_DIVIDER)

/* Starts all three converters, once. */
void adc_on(void);
/* The channel of a pin, the same for all converters that reach it; -1 for none. */
int adc_channel(hal_pin pin);
bool adc_reaches(uint32_t adc, hal_pin pin);
/* Sampling time of a channel; nothing may be converting. */
void adc_sampling(uint32_t adc, uint32_t channel, uint32_t code);

#endif
