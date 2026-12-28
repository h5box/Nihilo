/* stm32.h - what the drivers that the STM32F4 lends have to know of an STM32F103, and not for programs: its clocks,
 * where its units are and the numbers of its interrupts. RM is RM0008 Rev 9, whose table 1 has the addresses and
 * table 53 the interrupts; DS the datasheet DS5319 Rev 20. */
#ifndef STM32_H
#define STM32_H

#include "board.h"

/* HCLK, and the clocks of the two buses: DS table 9. The internal oscillator gets no further than 64 MHz (RM figure 8).
 */
#if BOARD_CHIP_HSE_HERTZ
#define HERTZ 72000000u
#else
#define HERTZ 64000000u
#endif
#define APB1_HERTZ (HERTZ / 2)
#define APB2_HERTZ HERTZ

#include "../../stm32f4/fw/stm32_common.h"

#define RCC_ 0x40021000u
#define RCC_CR (RCC_ + 0x00)
#define RCC_CFGR (RCC_ + 0x04)
#define RCC_APB2RSTR (RCC_ + 0x0c)
#define RCC_APB1RSTR (RCC_ + 0x10)
#define RCC_APB2ENR (RCC_ + 0x18)
#define RCC_APB1ENR (RCC_ + 0x1c)
#define RCC_CSR (RCC_ + 0x24)
#define FLASH_ACR 0x40022000u
#define AFIO_MAPR 0x40010004u

/* The registers of a port lie elsewhere than with the STM32F4, and four bits say what a pin does: hal_pins.c. */
#undef PORT_OF
#undef GPIO_MODER
#undef GPIO_OTYPER
#undef GPIO_OSPEEDR
#undef GPIO_PUPDR
#undef GPIO_IDR
#undef GPIO_BSRR
#undef GPIO_AFR
#define PORT_OF(pin) (0x40010800u + 0x400u * ((uint32_t)(pin) >> 4))
#define GPIO_CR(pin) (PORT_OF(pin) + 4 * (((uint32_t)(pin) & 15) >> 3))
#define GPIO_IDR(pin) (PORT_OF(pin) + 0x08)
#define GPIO_BSRR(pin) (PORT_OF(pin) + 0x10)

/* LSI at its fastest, DS table 25; with it the watchdog counts no further. */
#define SLOW_KHZ_MAX 60
#define LONGEST_MS 17000

/* The serial ports: where a unit is, its clock and that clock's enable, and its interrupt */
#define SERIAL_PORTS(U)                                                                                                \
    U(USART1, 0x40013800, APB2_HERTZ, RCC_APB2ENR, 14, 37)                                                             \
    U(USART2, 0x40004400, APB1_HERTZ, RCC_APB1ENR, 17, 38)                                                             \
    U(USART3, 0x40004800, APB1_HERTZ, RCC_APB1ENR, 18, 39)

#define SPI_BUSES(U)                                                                                                   \
    U(SPI1, 0x40013000, RCC_APB2ENR, APB2_HERTZ, 12)                                                                   \
    U(SPI2, 0x40003800, RCC_APB1ENR, APB1_HERTZ, 14)
#define SPI_HERTZ_MAX 18000000u /* DS table 43 */

#define I2C_BUSES(U) U(I2C1, 0x40005400, 21) U(I2C2, 0x40005800, 22)
/* ES096 Rev 15, 2.8.5: from here to 100 kHz the time before a second START may be too short. */
#define I2C_STANDARD_MAX 88000u
/* ES096 2.8.7: a filter may have stuck at a low level since the start, until its line moves. */
#define I2C_FILTER_STICKS

/* The timers: address, whether on APB2 and with a break input, bit of its clock and of its reset. RM figure 8: a timer
 * runs with HCLK, for the slower bus has its clock doubled for them. */
#define TIMERS(T)                                                                                                      \
    T(TIM1, 0x40012c00, 1, 1, 11)                                                                                      \
    T(TIM2, 0x40000000, 0, 0, 0)                                                                                       \
    T(TIM3, 0x40000400, 0, 0, 1)                                                                                       \
    T(TIM4, 0x40000800, 0, 0, 2)
#define TIMER_HERTZ(fast_bus) ((void)(fast_bus), HERTZ)
/* That of hal_timer.h */
#define BEAT 0x40000800u
enum { HAL_BEAT = HAL_TIM4, IRQ_BEAT = 30 };
#define BEAT_IRQHandler TIM4_IRQHandler
#define IS_WIDE(timer) ((void)(timer), false)

#endif
