/* stm32.h - what the drivers of this package share, and not for programs: addresses of registers,
 * and the order of the interrupts. RM is RM0440 Rev 8; its table 3 has the addresses, table 100 the
 * interrupts. For the STM32G031 these are tables 5 and 61 of RM0444 Rev 6, which is cited by its name. */
#ifndef STM32_H
#define STM32_H

#include "hal.h"

#include <stm32_io.h>

#define BIT(n) (1u << (n))
#define COUNT(array) (sizeof(array) / sizeof *(array))

/* HCLK, and the clock of both buses and of all peripherals that no driver gives another one */
#ifdef STM32G031
#define HERTZ 64000000u
#else
#define HERTZ 170000000u
#endif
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

#define RCC_ 0x40021000u
#define RCC_CR (RCC_ + 0x00)
#define RCC_CFGR (RCC_ + 0x08)
#define RCC_PLLCFGR (RCC_ + 0x0c)
#ifdef STM32G031
/* One bus that is called APB; the names here are those of the registers that do the same in an STM32G4. */
#define RCC_APB1RSTR1 (RCC_ + 0x2c)
#define RCC_APB2RSTR (RCC_ + 0x30)
#define RCC_IOPENR (RCC_ + 0x34)
#define RCC_AHB1ENR (RCC_ + 0x38)
#define RCC_APB1ENR1 (RCC_ + 0x3c)
#define RCC_APB2ENR (RCC_ + 0x40)
#define RCC_CSR (RCC_ + 0x60)
#else
#define RCC_APB1RSTR1 (RCC_ + 0x38)
#define RCC_APB1RSTR2 (RCC_ + 0x3c)
#define RCC_APB2RSTR (RCC_ + 0x40)
#define RCC_AHB2RSTR (RCC_ + 0x2c)
#define RCC_AHB1ENR (RCC_ + 0x48)
#define RCC_AHB2ENR (RCC_ + 0x4c)
#define RCC_APB1ENR1 (RCC_ + 0x58)
#define RCC_APB1ENR2 (RCC_ + 0x5c)
#define RCC_APB2ENR (RCC_ + 0x60)
#define RCC_CCIPR (RCC_ + 0x88)
#define RCC_CSR (RCC_ + 0x94)
#endif
#define FLASH_ 0x40022000u
#define FLASH_ACR (FLASH_ + 0x00)
#define FLASH_KEYR (FLASH_ + 0x08)
#define FLASH_SR (FLASH_ + 0x10)
#define FLASH_CR (FLASH_ + 0x14)
#define FLASH_ECCR (FLASH_ + 0x18)
#define PWR_CR3 0x40007008u
#define PWR_SR2 0x40007014u
#define PWR_CR5 0x40007080u

#ifdef STM32G031
#define PORTS 0x50000000u
#else
#define PORTS 0x48000000u
#endif
#define PORT_OF(pin) (PORTS + 0x400u * ((uint32_t)(pin) >> 4))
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
#define NVIC_ICPR(irq) (0xe000e280u + 4 * ((uint32_t)(irq) / 32))
#define NVIC_IPR(irq) (0xe000e400u + ((uint32_t)(irq) & ~3u))
#define SCB_ICSR 0xe000ed04u
#define SCB_AIRCR 0xe000ed0cu
#define SCB_SHPR(exception) (0xe000ed14u + ((uint32_t)(exception) & ~3u))
#define SCB_CPACR 0xe000ed88u
#define DEMCR 0xe000edfcu
#define DWT_CTRL 0xe0001000u
#define DWT_CYCCNT 0xe0001004u

#define SYSRESETREQ (0x05fau << 16 | BIT(2))

/* Who interrupts whom: the lower number goes first. An STM32G4 has sixteen, an STM32G0 these four. */
enum { FIRST_MOTOR = 0, FIRST_TIME = 1, FIRST_BUSES = 2, FIRST_BEAT = 3 };
#ifdef STM32G031
#define PRIORITY_AT 6
#else
#define PRIORITY_AT 4
#endif

enum { IRQ_ADC1_2 = 18 };

/* The controllers of I2C, their clock and that clock's enable */
#ifdef STM32G031
#define I2C_BUSES(U) U(I2C1, 0x40005400, RCC_APB1ENR1, 21) U(I2C2, 0x40005800, RCC_APB1ENR1, 22)
#elif defined STM32G474
#define I2C_BUSES(U)                                                                                                   \
    U(I2C1, 0x40005400, RCC_APB1ENR1, 21)                                                                              \
    U(I2C2, 0x40005800, RCC_APB1ENR1, 22)                                                                              \
    U(I2C3, 0x40007800, RCC_APB1ENR1, 30)                                                                              \
    U(I2C4, 0x40008400, RCC_APB1ENR2, 1)
#else
#define I2C_BUSES(U)                                                                                                   \
    U(I2C1, 0x40005400, RCC_APB1ENR1, 21)                                                                              \
    U(I2C2, 0x40005800, RCC_APB1ENR1, 22)                                                                              \
    U(I2C3, 0x40007800, RCC_APB1ENR1, 30)
#endif
#define I2C_HERTZ HERTZ
/* One of the four priorities in a register, which a Cortex-M0+ only writes as a whole */
static inline void priority_put(uint32_t address, int which, int priority) {
    uint32_t at = 8 * ((uint32_t)which & 3), old = io_irq_off();
    io_change(address, 0xffu << at, (uint32_t)priority << (at + PRIORITY_AT));
    io_irq_restore(old);
}
static inline void irq_enable(int irq, int priority) {
    priority_put(NVIC_IPR(irq), irq, priority);
    io_put(NVIC_ISER(irq), BIT(irq & 31));
}

/* Interrupts off, and as they were before. Those of a motor too, so only for a few cycles. */
static inline uint32_t irqs_off(void) {
    return io_irq_off();
}
static inline void irqs_back(uint32_t mask) {
    io_irq_restore(mask);
}

/* Switches clocks on in one of RCC_xENR and waits until they answer, two cycles (RM 7.2.17). An interrupt that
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

/* Cycles of HCLK; stands still while the core sleeps. A Cortex-M0+ has no such counter and takes ticks(). */
uint32_t ticks(void);
static inline uint32_t cycles(void) {
#ifdef STM32G031
    return ticks();
#else
    return io_get(DWT_CYCCNT);
#endif
}
static inline void wait_cycles(uint32_t since, uint32_t n) {
#ifdef NIHILO_NATIVE
    uint32_t gone = cycles() - since;
    if (gone < n)
        nh_native_pass(n - gone);
#endif
    while (cycles() - since < n) {
    }
}
static inline uint32_t cycles_of_ns(uint32_t ns) {
    return (uint32_t)(((uint64_t)ns * PER_US + 999) / 1000);
}

/* For what runs in every period of a motor: from the flash, each line of 32 bytes that the cache lacks costs
 * some 20 cycles, and a large main() leaves nothing in there. */
#ifdef NIHILO_NATIVE
#define IN_RAM
#else
#define IN_RAM __attribute__((section(".ramcode"), noinline))
#endif

/* Cycles since the start; goes on while the core sleeps, wraps around. */
uint32_t ticks(void);

#ifdef STM32G031
/* Sets bits of a register and waits until others have become 0, without the flash, and with interrupts
 * off. The time is right afterwards. */
void without_flash(uint32_t address, uint32_t bits, uint32_t busy, uint32_t mask);
#else
/* Calls a function during which the core stands still, for up to 20 s, and interrupts with it. The time
 * is right afterwards. */
void stand_still(void (*during)(uint32_t), uint32_t argument);
#endif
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
#define TIM_B2IF BIT(8)
#define TIM_EGR(tim) ((tim) + 0x14)
#define TIM_UG BIT(0)
#define TIM_CCMR(tim, channel) ((tim) + 0x18 + 4 * (((channel) - 1) / 2))
#define TIM_PWM1_PRELOADED 0x68u /* OCxM and OCxPE of a channel */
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
#define TIM_BK2E BIT(24)
#define TIM_BK2P BIT(25)
#define TIM_AF1(tim) ((tim) + 0x60)

/* Switches the clock of a timer on and returns its address. */
uint32_t timer_on(uint8_t timer);
/* The same, and everything in it as after a reset. */
uint32_t timer_fresh(uint8_t timer);
/* Lets the outputs of a timer on that has a switch for all of them. */
void timer_drives(uint8_t timer);

/* ------------------------------------------------------------- converters */

#ifndef STM32G031 /* whose hal_adc_g0.c is by itself */
#define ADC1 0x50000000u
#define ADC2 0x50000100u
#define ADC3 0x50000400u
#define ADC5 0x50000600u
#define ADC_ISR(adc) ((adc) + 0x00)
#define ADC_IER(adc) ((adc) + 0x04)
#define ADC_CR(adc) ((adc) + 0x08)
#define ADC_CFGR(adc) ((adc) + 0x0c)
#define ADC_CFGR2(adc) ((adc) + 0x10)
#define ADC_SMPR(adc, channel) ((adc) + 0x14 + 4 * ((channel) / 10))
#define ADC_SQR1(adc) ((adc) + 0x30)
#define ADC_DR(adc) ((adc) + 0x40)
#define ADC_JSQR(adc) ((adc) + 0x4c)
#define ADC_JDR(adc, rank) ((adc) + 0x7c + 4 * (rank)) /* from 1 */
#define ADC12_CCR 0x50000308u
#define ADC345_CCR 0x50000708u
#define ADRDY BIT(0)
#define EOC BIT(2)
#define JEOS BIT(6)
#define ADEN BIT(0)
#define ADSTART BIT(2)
#define JADSTART BIT(3)
#define ADSTP BIT(4)
#define JADSTP BIT(5)

/* Their clock is SYSCLK divided by 6, 28.3 MHz; hal_adc.c says why. A trigger waits for it up to one of its
 * cycles, 35 ns. A conversion to 12 bits lasts 12.5 of these cycles behind the sampling time (RM 21.4.16). */
#define ADC_DIVIDER 6
/* Codes of sampling times, RM 21.7.6, and 2 * (time + 12.5) */
enum { SAMPLE_12_5 = 2, SAMPLE_24_5 = 3, SAMPLE_47_5 = 4, SAMPLE_247_5 = 6 };
#define ADC_BUS_CYCLES(halves) ((halves) * ADC_DIVIDER / 2)
/* hal_adc_read(), with six clocks until it has begun and one after a trigger has let it go on */
#define ADC_READ_CYCLES ADC_BUS_CYCLES(2 * 47 + 1 + 25 + 14)
#define ADC_INPUT_CYCLES ADC_BUS_CYCLES(2 * 24 + 1 + 25)
#define ADC_CURRENT_CYCLES ADC_BUS_CYCLES(2 * 12 + 1 + 25)

/* DS table 60, tLATRINJ: 1.5 to 3.5 of the converter's cycles, less if none is broken off */
#define ADC_LATENCY_CYCLES ADC_BUS_CYCLES(4)

/* Starts both converters, once. */
void adc_on(void);
/* The channel of ADC1 or ADC2 that reaches a pin; 0 for none. */
uint32_t adc_channel(uint32_t adc, hal_pin pin);
/* Sampling time of a channel; nothing may be converting. */
void adc_sampling(uint32_t adc, uint32_t channel, uint32_t code);
#endif

#endif
