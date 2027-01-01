/* rp2040.h - registers of the RP2040 and what its drivers share. DS is the datasheet of the RP2040. */
#ifndef RP2040_H
#define RP2040_H

#include <stdbool.h>
#include <stddef.h>

#include "hal.h"
#include <rp2040_io.h>

#define BIT(n) (1u << (n))

/* clk_sys and clk_peri; clk_ref is the crystal; clk_adc and clk_usb are 48 MHz. */
#define HERTZ 125000000u
#define PER_US (HERTZ / 1000000u)

/* DS 2.1.2: three more addresses for each register, at which a write changes the bits that are 1. */
__attribute__((always_inline)) static inline void io_set(uint32_t address, uint32_t bits) {
    io_put(address + 0x2000, bits);
}
__attribute__((always_inline)) static inline void io_clear(uint32_t address, uint32_t bits) {
    io_put(address + 0x3000, bits);
}
/* The bits of `mask` become those of `value`, and nobody can come in between. */
__attribute__((always_inline)) static inline void io_change(uint32_t address, uint32_t mask, uint32_t value) {
    io_put(address + 0x1000, (io_get(address) ^ value) & mask);
}

#define SYSINFO_CHIP_ID 0x40000000u
#define CLOCKS_CTRL(n) (0x40008000u + 12 * (n))
#define CLOCKS_DIV(n) (0x40008004u + 12 * (n))
#define CLOCKS_SELECTED(n) (0x40008008u + 12 * (n))
enum { CLK_REF = 4, CLK_SYS, CLK_PERI, CLK_USB, CLK_ADC };
#define CLOCKS_RESUS_CTRL 0x40008078u
#define RESETS_RESET 0x4000c000u
#define RESETS_DONE 0x4000c008u
#define PSM_WDSEL 0x40010008u
#define IO_CTRL(pin) (0x40014004u + 8 * (pin))
#define PADS_GPIO(pin) (0x4001c004u + 4 * (pin))
#define XOSC_CTRL 0x40024000u
#define XOSC_STATUS 0x40024004u
#define PLL_SYS 0x40028000u
#define PLL_USB 0x4002c000u
#define UART0 0x40034000u
#define UART1 0x40038000u
#define UART_FR(u) ((u) + 0x18)
#define UART_BUSY BIT(3)
#define SPI0 0x4003c000u
#define SPI1 0x40040000u
#define ADC_CS 0x4004c000u
#define ADC_RESULT 0x4004c004u
#define PWM_SLICE(n) (0x40050000u + 0x14 * (n))
#define PWM_INTR 0x400500a4u
#define TIMER_ALARM(n) (0x40054010u + 4 * (n))
#define TIMER_ARMED 0x40054020u
#define TIMER_RAWH 0x40054024u
#define TIMER_RAWL 0x40054028u
#define TIMER_INTR 0x40054034u
#define TIMER_INTE 0x40054038u
#define WATCHDOG_CTRL 0x40058000u
#define WATCHDOG_LOAD 0x40058004u
#define WATCHDOG_REASON 0x40058008u
#define WATCHDOG_SCRATCH(n) (0x4005800cu + 4 * (n))
#define WATCHDOG_TICK 0x4005802cu
#define CHIP_RESET 0x40064008u
#define SIO_GPIO_IN 0xd0000004u
#define SIO_GPIO_OUT_SET 0xd0000014u
#define SIO_GPIO_OUT_CLR 0xd0000018u
#define SIO_GPIO_OE_SET 0xd0000024u
#define SIO_GPIO_OE_CLR 0xd0000028u

/* DS 2.14.3 */
enum {
    RESET_ADC = 0,
    RESET_IO_BANK0 = 5,
    RESET_PADS_BANK0 = 8,
    RESET_PIO0 = 10,
    RESET_PIO1 = 11,
    RESET_PLL_SYS = 12,
    RESET_PLL_USB = 13,
    RESET_PWM = 14,
    RESET_SPI0 = 16,
    RESET_SPI1 = 17,
    RESET_SYSINFO = 19,
    RESET_TIMER = 21,
    RESET_UART0 = 22,
    RESET_UART1 = 23,
    RESET_USBCTRL = 24,
};

/* The core */
#define SYST_CSR 0xe000e010u
#define SYST_RVR 0xe000e014u
#define SYST_CVR 0xe000e018u
#define NVIC_ISER(irq) (0xe000e100u + 4 * ((irq) / 32))
#define NVIC_ISPR(irq) (0xe000e200u + 4 * ((irq) / 32))
#define NVIC_ICPR(irq) (0xe000e280u + 4 * ((irq) / 32))
#define NVIC_IPR(irq) (0xe000e400u + 4 * ((irq) / 4))

/* Who interrupts whom: two bits. Bytes that come in cannot wait, the beat of hal_timer.h can, and the alarm that
 * only ends a sleep comes last. */
enum { FIRST_BUSES = 1, FIRST_BEAT = 2, FIRST_TIME = 3 };

/* hal_system.c */
void irq_enable(int irq, uint32_t priority);
/* Lets go of a block and waits until it answers. */
void block_on(int reset);
/* Whether the bits of `mask` get to `value` within so many microseconds */
bool turns(uint32_t address, uint32_t mask, uint32_t value, uint32_t us);
enum { NO_PULL = 0, PULL_DOWN = BIT(2), PULL_UP = BIT(3) };
void pin_function(hal_pin pin, uint32_t function, uint32_t pull);

/* hal_uart.c. DS 4.2.7.1: a bit is 16 times the divider, which has 6 bits behind the point. 0: there is none. */
uint32_t uart_divider(uint32_t baud);

#endif
