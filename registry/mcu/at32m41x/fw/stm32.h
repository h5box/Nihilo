/* stm32.h - what the drivers that the STM32 lend have to know of an AT32M41x, under the names that these have for it,
 * and not for programs: its clocks, where its units are and the numbers of its interrupts. RM is the reference manual,
 * V2.02, DS the datasheet, V2.03. */
#ifndef STM32_H
#define STM32_H

/* HCLK, and the clocks of the two buses, half of it: DS table 14 would allow as much as HCLK. */
#define HERTZ 180000000u
#define APB1_HERTZ (HERTZ / 2)
#define APB2_HERTZ (HERTZ / 2)

#include "../../stm32f4/fw/stm32_common.h"

/* CRM, RM table 4-1 */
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
#define CRM_PICLKS (RCC_ + 0x68)
#define CRM_MISC2 (RCC_ + 0xa4)
#define FLASH_PSR 0x40023c00u
#define FLASH_UNLOCK 0x40023c04u
#define FLASH_STS 0x40023c0cu
#define FLASH_CTRL 0x40023c10u
#define FLASH_ADDR 0x40023c14u
#define PWC_LDOOV 0x40007010u
#define DEBUG_CTRL 0xe0042004u

/* In RCC_AHB1ENR: ports A, B, C and F */
#define PORT_CLOCKS 0x27u
/* In GPIOx_ODRVR, for signals: 6 mA at a loss of 0.4 V, as after a reset 4 (RM 6.3.3, DS table 36) */
#define SIGNAL_DRIVE 1u
/* RM 3.7.1, PWC_CTRL: the regulator in its low-power mode, of which start_clock() chooses the lowest */
#define PWR_STOP BIT(0)
#define PWR_MODES 3u

/* The line of EXINT that the wake-up timer of ERTC has, RM figure 8-1 */
#define EXTI_RTC BIT(20)

/* LICK at its fastest, DS table 31 */
#define SLOW_KHZ_MAX 45

enum { IRQ_ADC = 18, IRQ_BEAT = 55 };

/* Where a unit is, its clock and that clock's enable, and its interrupt */
#define SERIAL_PORTS(U)                                                                                                \
    U(USART1, 0x40011000, APB2_HERTZ, RCC_APB2ENR, 4, 37)                                                              \
    U(USART2, 0x40004400, APB1_HERTZ, RCC_APB1ENR, 17, 38)
#define SPI_BUSES(U)                                                                                                   \
    U(SPI1, 0x40013000, RCC_APB2ENR, APB2_HERTZ, 12)                                                                   \
    U(SPI2, 0x40003800, RCC_APB1ENR, APB1_HERTZ, 14)
#define SPI_HERTZ_MAX 40000000u /* DS table 40 */
#define I2C_BUSES(U) U(I2C1, 0x40005400, RCC_APB1ENR, 21) U(I2C2, 0x40005800, RCC_APB1ENR, 22)
#define I2C_HERTZ APB1_HERTZ
/* Address, whether on APB2, with a break input, bit of its clock and of its reset. RM figure 4-1: a timer runs twice
 * as fast as a bus that is divided. */
#define TIMERS(T)                                                                                                      \
    T(TMR1, 0x40010000, 1, 1, 0)                                                                                       \
    T(TMR3, 0x40000400, 0, 0, 1)                                                                                       \
    T(TMR4, 0x40000800, 0, 0, 2)                                                                                       \
    T(TMR7, 0x40001400, 0, 0, 5)                                                                                       \
    T(TMR9, 0x40014000, 1, 1, 16)                                                                                      \
    T(TMR10, 0x40014400, 1, 1, 17)                                                                                     \
    T(TMR11, 0x40014800, 1, 1, 18)
#define TIMER_HERTZ(fast_bus) ((void)(fast_bus), HERTZ)
/* That of hal_timer.h, and those with 32 bits: none */
#define BEAT 0x40001400u
enum { HAL_BEAT = HAL_TMR7 };
#define BEAT_IRQHandler TMR7_GLOBAL_IRQHandler
#define IS_WIDE(timer) ((void)(timer), false)

static inline uint32_t cycles(void) {
    return io_get(DWT_CYCCNT);
}

/* ------------------------------------------------------------- converters */

#define ADC1 0x40012000u
#define ADC2 0x40012100u
#define ADC_CLOCKS (3 * BIT(8)) /* in RCC_APB2ENR */
#define ADC_STS(adc) ((adc) + 0x00)
#define OCCE BIT(1)
#define RDY BIT(6)
#define ADC_CTRL1(adc) ((adc) + 0x04)
#define SQEN BIT(8)
#define ADC_CTRL2(adc) ((adc) + 0x08)
#define ADCEN BIT(0)
#define ADCAL BIT(2)
#define ADCALINIT BIT(3)
#define OCSWTRG BIT(30)
#define ADC_OSQ3(adc) ((adc) + 0x34)
#define ADC_JSQR(adc) ((adc) + 0x38)
#define ADC_ODT(adc) ((adc) + 0x4c)
#define ADC_CCTRL 0x40012304u
#define ITSRVEN BIT(23)

/* ADCCLK, RM 18.6.17: 30 MHz, of the 35 that DS table 42 allows */
#define ADC_DIVIDER 6
/* Codes of sampling times, RM 18.6.4 */
enum { SAMPLE_13 = 2, SAMPLE_28 = 3, SAMPLE_41 = 4, SAMPLE_239 = 7 };

/* Starts both converters, once. */
void adc_on(void);
/* The channel that brings a pin to a converter, -1 for none */
int adc_channel(uint32_t adc, hal_pin pin);
/* Sampling time of a channel; nothing may be converting. */
void adc_sampling(uint32_t adc, uint32_t channel, uint32_t code);
/* One conversion of main(), 0..4095 */
uint32_t adc_convert(uint32_t adc, uint32_t channel);

#endif
