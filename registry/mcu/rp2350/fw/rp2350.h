/* rp2350.h - registers of the RP2350 and what its drivers share. DS is the datasheet of the RP2350 of
 * 19 November 2026. */
#ifndef RP2350_H
#define RP2350_H

#include <stdbool.h>
#include <stddef.h>

#include "hal.h"
#include <rp2350_io.h>

#define BIT(n) (1u << (n))

/* clk_sys and clk_peri; clk_ref is the crystal; clk_adc and clk_usb are 48 MHz. */
#define HERTZ 150000000u
#define PER_US (HERTZ / 1000000u)

/* DS 2.1.3: three more addresses for each register, at which a write changes the bits that are 1. */
static inline void io_set(uint32_t address, uint32_t bits) {
    io_put(address + 0x2000, bits);
}
static inline void io_clear(uint32_t address, uint32_t bits) {
    io_put(address + 0x3000, bits);
}
/* The bits of `mask` become those of `value`, and nobody can come in between. */
static inline void io_change(uint32_t address, uint32_t mask, uint32_t value) {
    io_put(address + 0x1000, (io_get(address) ^ value) & mask);
}

#define CLOCKS_CTRL(n) (0x40010000u + 12 * (n))
#define CLOCKS_DIV(n) (0x40010004u + 12 * (n))
#define CLOCKS_SELECTED(n) (0x40010008u + 12 * (n))
enum { CLK_REF = 4, CLK_SYS, CLK_PERI, CLK_HSTX, CLK_USB, CLK_ADC };
#define CLOCKS_RESUS_CTRL 0x40010084u
#define PSM_WDSEL 0x40018008u
#define RESETS_RESET 0x40020000u
#define RESETS_DONE 0x40020008u
#define IO_CTRL(pin) (0x40028004u + 8 * (pin))
#define PADS_GPIO(pin) (0x40038004u + 4 * (pin))
#define XOSC_CTRL 0x40048000u
#define XOSC_STATUS 0x40048004u
#define PLL_SYS 0x40050000u
#define PLL_USB 0x40058000u
#define UART0 0x40070000u
#define UART1 0x40078000u
#define UART_FR(u) ((u) + 0x18)
#define UART_BUSY BIT(3)
#define SPI0 0x40080000u
#define SPI1 0x40088000u
#define ADC_CS 0x400a0000u
#define ADC_RESULT 0x400a0004u
#define PWM_SLICE(n) (0x400a8000u + 0x14 * (n))
#define PWM_INTR 0x400a80f4u
#define TIMER0 0x400b0000u
#define TIMER1 0x400b8000u
#define WATCHDOG_CTRL 0x400d8000u
#define WATCHDOG_LOAD 0x400d8004u
#define WATCHDOG_REASON 0x400d8008u
#define WATCHDOG_SCRATCH(n) (0x400d800cu + 4 * (n))
#define POWMAN_CHIP_RESET 0x4010002cu
#define TICKS(n) (0x40108000u + 12 * (n)) /* then the cycles */
enum { TICK_TIMER0 = 2, TICK_TIMER1, TICK_WATCHDOG };
#define SIO_GPIO_IN 0xd0000004u
#define SIO_GPIO_OUT_SET 0xd0000018u
#define SIO_GPIO_OUT_CLR 0xd0000020u
#define SIO_GPIO_OE_SET 0xd0000038u
#define SIO_GPIO_OE_CLR 0xd0000040u

/* DS 7.5.3 */
enum {
    RESET_ADC = 0,
    RESET_IO_BANK0 = 6,
    RESET_PADS_BANK0 = 9,
    RESET_PIO1 = 12,
    RESET_PLL_SYS = 14,
    RESET_PLL_USB = 15,
    RESET_PWM = 16,
    RESET_SPI0 = 18,
    RESET_SPI1 = 19,
    RESET_TIMER0 = 23,
    RESET_TIMER1 = 24,
    RESET_UART0 = 26,
    RESET_UART1 = 27,
    RESET_USBCTRL = 28,
};

/* TIMER0 and TIMER1 */
#define TIMER_ALARM(timer, n) ((timer) + 0x10 + 4 * (n))
#define TIMER_ARMED(timer) ((timer) + 0x20)
#define TIMER_RAWH(timer) ((timer) + 0x24)
#define TIMER_RAWL(timer) ((timer) + 0x28)
#define TIMER_SOURCE(timer) ((timer) + 0x38)
#define TIMER_INTR(timer) ((timer) + 0x3c)
#define TIMER_INTE(timer) ((timer) + 0x40)

/* The core */
#define NVIC_ISER(irq) (0xe000e100u + 4 * ((irq) / 32))
#define NVIC_ISPR(irq) (0xe000e200u + 4 * ((irq) / 32))
#define NVIC_ICPR(irq) (0xe000e280u + 4 * ((irq) / 32))
#define NVIC_IPR(irq) (0xe000e400u + 4 * ((irq) / 4))
#define DWT_CTRL 0xe0001000u
#define DWT_CYCCNT 0xe0001004u
#define DEMCR 0xe000edfcu

/* Who interrupts whom: DS 3.7.4.2, four bits. Bytes that come in cannot wait, the beat of hal_timer.h can, and
 * the alarm that only ends a sleep comes last. */
enum { FIRST_BUSES = 4, FIRST_BEAT = 8, FIRST_TIME = 15 };

/* hal_system.c */
void irq_enable(int irq, uint32_t priority);
/* Lets go of a block and waits until it answers. */
void block_on(int reset);
/* Whether the bits of `mask` get to `value` within so many microseconds */
bool turns(uint32_t address, uint32_t mask, uint32_t value, uint32_t us);
enum { NO_PULL = 0, PULL_DOWN = BIT(2), PULL_UP = BIT(3) };
void pin_function(hal_pin pin, uint32_t function, uint32_t pull);

/* hal_uart.c. DS 12.1.7.1: a bit is 16 times the divider, which has 6 bits behind the point. 0: there is none. */
uint32_t uart_divider(uint32_t baud);

#endif
