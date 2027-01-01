/* stm32_common.h - what the drivers share that this package lends to others whose chips are alike, and not for
 * programs. The file stm32.h of each chip includes it behind what that chip has of its own. RM is RM0090 Rev 23. */
#ifndef STM32_COMMON_H
#define STM32_COMMON_H

#include "hal.h"

#include <stm32_io.h>

#define BIT(n) (1u << (n))
#define COUNT(array) (sizeof(array) / sizeof *(array))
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

/* -------------------------------------------------------------------- pins */

#define PORT_OF(pin) (0x40020000u + 0x400u * ((uint32_t)(pin) >> 4))
#define MASK_OF(pin) (1u << ((pin) & 15))
#define GPIO_MODER(pin) (PORT_OF(pin) + 0x00)
#define GPIO_OTYPER(pin) (PORT_OF(pin) + 0x04)
#define GPIO_OSPEEDR(pin) (PORT_OF(pin) + 0x08)
#define GPIO_PUPDR(pin) (PORT_OF(pin) + 0x0c)
#define GPIO_IDR(pin) (PORT_OF(pin) + 0x10)
#define GPIO_BSRR(pin) (PORT_OF(pin) + 0x18)
#define GPIO_AFR(pin) (PORT_OF(pin) + 0x20 + 4 * (((uint32_t)(pin) & 15) >> 3))

/* Switches the ports on, before anything else of the chip but time. */
void pins_on(void);
/* A pin for a signal of a peripheral. LISTENS: the chip only hears it, which is one with PUSH_PULL here; the STM32F103
 * makes a difference. */
enum { PUSH_PULL, OPEN_DRAIN, LISTENS };
enum { NO_PULL, PULL_UP, PULL_DOWN };
void pin_signal(hal_signal to, int output, int pull);

/* -------------------------------------------------------------- the core */

#define SYST_CSR 0xe000e010u
#define SYST_RVR 0xe000e014u
#define SYST_CVR 0xe000e018u
#define NVIC_ISER(irq) (0xe000e100u + 4 * ((uint32_t)(irq) / 32))
#define NVIC_ICPR(irq) (0xe000e280u + 4 * ((uint32_t)(irq) / 32))
#define NVIC_IPR(irq) (0xe000e400u + (uint32_t)(irq))
#define SCB_ICSR 0xe000ed04u
#define SCB_VTOR 0xe000ed08u
#define SCB_AIRCR 0xe000ed0cu
#define SCB_CCR 0xe000ed14u
#define SCB_SHPR(exception) (0xe000ed14u + (uint32_t)(exception))
#define SCB_CPACR 0xe000ed88u
#define DEMCR 0xe000edfcu
#define DWT_CTRL 0xe0001000u
#define DWT_CYCCNT 0xe0001004u

#define SYSRESETREQ (0x05fau << 16 | BIT(2))

/* Who interrupts whom: the lower number goes first. The chip has sixteen. */
enum { FIRST_MOTOR = 0, FIRST_TIME = 1, FIRST_BUSES = 2, FIRST_BEAT = 3 };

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

/* Switches clocks on in one of RCC_xENR and waits until they answer, some cycles (RM 7.2.12). An interrupt that
 * switched one on between reading and writing would have it off again. */
static inline void clocks_on(uint32_t enable, uint32_t bits) {
    uint32_t mask = irqs_off();
    io_set(enable, bits);
    io_get(enable);
    irqs_back(mask);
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

static inline void wait_cycles(uint32_t since, uint32_t n) {
    while (io_get(DWT_CYCCNT) - since < n) {
    }
}
static inline uint32_t cycles_of_ns(uint32_t ns) {
    return (uint32_t)(((uint64_t)ns * PER_US + 999) / 1000);
}

/* For what runs in every period of a motor: the flash of an AT32M412 waits five cycles, and that of an STM32F405 what
 * its cache lacks. */
#define IN_RAM __attribute__((section(".ramcode"), noinline))

/* Cycles since the start, also while the core sleeps; wraps around. */
uint32_t ticks(void);
/* Calls the function, which keeps the core from its instructions for longer than a millisecond, with interrupts off,
 * and adds to the time what has passed. */
void stand_still(void (*during)(uint32_t), uint32_t argument);
/* Milliseconds since the start, and the cycles of the one that runs; and another number of them, of which the next
 * begins now. */
uint32_t time_now(uint32_t *cycles);
void time_set(uint32_t ms);
/* From the internal oscillator to HERTZ, as after a reset or a Stop mode */
void start_clock(void);
/* Waits until everything that has been written has left the serial ports. */
void uart_flush(void);
/* Waits, busy, until the bits have this value. False if they have not after `us`. */
bool turns(uint32_t address, uint32_t mask, uint32_t value, uint32_t us);

/* ---------------------------------------------------------------- timers */

#define TIM_CR1(tim) ((tim) + 0x00)
#define TIM_CEN BIT(0)
#define TIM_UDIS BIT(1)
#define TIM_URS BIT(2)
#define TIM_DIR BIT(4)
#define TIM_CENTRED BIT(5)
#define TIM_ARPE BIT(7)
#define TIM_CR2(tim) ((tim) + 0x04)
#define TIM_SMCR(tim) ((tim) + 0x08)
#define TIM_DIER(tim) ((tim) + 0x0c)
#define TIM_SR(tim) ((tim) + 0x10)
#define TIM_UIF BIT(0)
#define TIM_BIF BIT(7)
#define TIM_EGR(tim) ((tim) + 0x14)
#define TIM_UG BIT(0)
#define TIM_CCMR(tim, channel) ((tim) + 0x18 + 4 * (((channel) - 1) / 2))
#define TIM_PWM1_PRELOADED 0x68u
#define TIM_CCER(tim) ((tim) + 0x20)
#define TIM_CNT(tim) ((tim) + 0x24)
#define TIM_PSC(tim) ((tim) + 0x28)
#define TIM_ARR(tim) ((tim) + 0x2c)
#define TIM_RCR(tim) ((tim) + 0x30)
#define TIM_CCR(tim, channel) ((tim) + 0x30 + 4 * (channel))
#define TIM_BDTR(tim) ((tim) + 0x44)
#define TIM_OSSI BIT(10)
#define TIM_OSSR BIT(11)
#define TIM_BKE BIT(12)
#define TIM_BKP BIT(13)
#define TIM_MOE BIT(15)

/* Switches the clock of a timer on and returns its address. */
uint32_t timer_on(uint8_t timer);
/* What it counts per second */
uint32_t timer_hertz(uint8_t timer);
/* Lets the outputs of a timer that has a break input out. */
void timer_drives(uint8_t timer);
/* The same, and everything in it as after a reset. */
uint32_t timer_fresh(uint8_t timer);

#endif
