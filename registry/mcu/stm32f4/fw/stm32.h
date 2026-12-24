/* stm32.h - what the drivers of this package share, and not for programs: addresses of registers,
 * and the order of the interrupts. RM is RM0090 Rev 23; its table 1 has the addresses, table 61 the
 * interrupts. */
#ifndef STM32_H
#define STM32_H

#include "hal.h"

#include <stm32_io.h>

#define BIT(n) (1u << (n))
#define COUNT(array) (sizeof(array) / sizeof *(array))

/* HCLK, and the clocks of the two buses, which bear no more: DS8626 table 14 */
#define HERTZ 168000000u
#define APB1_HERTZ (HERTZ / 4)
#define APB2_HERTZ (HERTZ / 2)
#define PER_US (HERTZ / 1000000)
#define PER_MS (HERTZ / 1000)

static inline void io_change(uint32_t address, uint32_t mask, uint32_t value) {
    io_put(address, (io_get(address) & ~mask) | value);
}
static inline void io_set(uint32_t address, uint32_t bits) {
    io_put(address, io_get(address) | bits);
}
static inline void io_clear(uint32_t address, uint32_t bits) {
    io_put(address, io_get(address) & ~bits);
}

/* ---------------------------------------------------------- clocks and pins */

#define RCC_ 0x40023800u
#define RCC_CR (RCC_ + 0x00)
#define RCC_PLLCFGR (RCC_ + 0x04)
#define RCC_CFGR (RCC_ + 0x08)
#define RCC_AHB1ENR (RCC_ + 0x30)
#define RCC_APB1ENR (RCC_ + 0x40)
#define RCC_APB2ENR (RCC_ + 0x44)
#define RCC_CSR (RCC_ + 0x74)
#define FLASH_ACR 0x40023c00u

#define PORT_OF(pin) (0x40020000u + 0x400u * ((uint32_t)(pin) >> 4))
#define MASK_OF(pin) (1u << ((pin) & 15))
#define GPIO_MODER(pin) (PORT_OF(pin) + 0x00)
#define GPIO_OTYPER(pin) (PORT_OF(pin) + 0x04)
#define GPIO_OSPEEDR(pin) (PORT_OF(pin) + 0x08)
#define GPIO_PUPDR(pin) (PORT_OF(pin) + 0x0c)
#define GPIO_IDR(pin) (PORT_OF(pin) + 0x10)
#define GPIO_BSRR(pin) (PORT_OF(pin) + 0x18)
#define GPIO_AFR(pin) (PORT_OF(pin) + 0x20 + 4 * (((uint32_t)(pin) & 15) >> 3))

/* A pin for a signal of a peripheral */
enum { PUSH_PULL = 0, OPEN_DRAIN = 1 };
enum { NO_PULL, PULL_UP, PULL_DOWN };
void pin_signal(hal_signal to, int output, int pull);

/* -------------------------------------------------------------- the core */

#define SYST_CSR 0xe000e010u
#define SYST_RVR 0xe000e014u
#define SYST_CVR 0xe000e018u
#define NVIC_ISER(irq) (0xe000e100u + 4 * ((uint32_t)(irq) / 32))
#define NVIC_IPR(irq) (0xe000e400u + (uint32_t)(irq))
#define SCB_ICSR 0xe000ed04u
#define SCB_AIRCR 0xe000ed0cu
#define SCB_SHPR(exception) (0xe000ed14u + (uint32_t)(exception))
#define SCB_CPACR 0xe000ed88u
#define DEMCR 0xe000edfcu
#define DWT_CTRL 0xe0001000u
#define DWT_CYCCNT 0xe0001004u

#define SYSRESETREQ (0x05fau << 16 | BIT(2))

/* Who interrupts whom: the lower number goes first. The chip has sixteen. */
enum { FIRST_TIME = 1, FIRST_BUSES = 2 };

static inline void irq_enable(int irq, int priority) {
    io_put8(NVIC_IPR(irq), (uint32_t)priority << 4);
    io_put(NVIC_ISER(irq), BIT(irq & 31));
}

/* Interrupts off, and as they were before; only for a few cycles. */
static inline uint32_t irqs_off(void) {
    return io_irq_off();
}
static inline void irqs_back(uint32_t mask) {
    io_irq_restore(mask);
}

/* Sleeps unless *ready has become true; whoever sets it does so in an interrupt. An interrupt that
 * is masked ends the sleep all the same, so none can come between the question and the sleep. */
static inline void sleep_until(const volatile bool *ready) {
    while (!*ready) {
        uint32_t mask = irqs_off();
        if (!*ready)
            io_sleep();
        irqs_back(mask);
    }
}

#endif
