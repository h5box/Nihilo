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
enum { FIRST_MOTOR = 0, FIRST_TIME = 1, FIRST_BUSES = 2, FIRST_BEAT = 3 };
enum { IRQ_ADC = 18, IRQ_TIM7 = 55 };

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

/* ------------------------------------------------------------- converters */

#define ADC1 0x40012000u
#define ADC2 0x40012100u
#define ADC3 0x40012200u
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
