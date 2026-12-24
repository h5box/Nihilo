/* stm32.h - registers of the STM32G4 and small helpers, for the drivers of this directory only.
 * RM is RM0440 Rev 8; its table 3 has the addresses, table 100 the interrupts. */
#ifndef STM32_H
#define STM32_H

#include "hal.h"

#include <stm32_io.h>

#define BIT(n) (1u << (n))

/* The clock of core, buses and timers */
#define HERTZ 170000000u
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
#define RCC_APB1RSTR1 (RCC_ + 0x38)
#define RCC_APB1RSTR2 (RCC_ + 0x3c)
#define RCC_APB2RSTR (RCC_ + 0x40)
#define RCC_AHB1ENR (RCC_ + 0x48)
#define RCC_AHB2ENR (RCC_ + 0x4c)
#define RCC_APB1ENR1 (RCC_ + 0x58)
#define RCC_APB1ENR2 (RCC_ + 0x5c)
#define RCC_APB2ENR (RCC_ + 0x60)
#define RCC_CCIPR (RCC_ + 0x88)
#define RCC_CSR (RCC_ + 0x94)
#define FLASH_ACR 0x40022000u
#define PWR_CR3 0x40007008u
#define PWR_SR2 0x40007014u
#define PWR_CR5 0x40007080u

#define PORT_OF(pin) (0x48000000u + 0x400u * ((uint32_t)(pin) >> 4))
#define MASK_OF(pin) (1u << ((pin) & 15))
#define GPIO_MODER(pin) (PORT_OF(pin) + 0x00)
#define GPIO_OTYPER(pin) (PORT_OF(pin) + 0x04)
#define GPIO_OSPEEDR(pin) (PORT_OF(pin) + 0x08)
#define GPIO_PUPDR(pin) (PORT_OF(pin) + 0x0c)
#define GPIO_IDR(pin) (PORT_OF(pin) + 0x10)
#define GPIO_BSRR(pin) (PORT_OF(pin) + 0x18)
#define GPIO_AFR(pin) (PORT_OF(pin) + 0x20 + 4 * (((uint32_t)(pin) & 15) >> 3))

/* Gives a pin to a peripheral. Slew rates are RM 9.4.3's: 0 is good for some MHz, 3 for the fastest. */
typedef enum { PUSH_PULL, OPEN_DRAIN, PUSH_PULL_UP, OPEN_DRAIN_UP, INPUT_DOWN } pin_drive;
void pin_function(hal_pin pin, uint32_t number, pin_drive drive, uint32_t slew);

/* -------------------------------------------------------------- the core */

#define SYST_CSR 0xe000e010u
#define SYST_RVR 0xe000e014u
#define SYST_CVR 0xe000e018u
#define NVIC_ISER(irq) (0xe000e100u + 4 * ((uint32_t)(irq) / 32))
#define NVIC_ICPR(irq) (0xe000e280u + 4 * ((uint32_t)(irq) / 32))
#define NVIC_IPR(irq) (0xe000e400u + (uint32_t)(irq))
#define SCB_ICSR 0xe000ed04u
#define SCB_AIRCR 0xe000ed0cu
#define SCB_SHPR(exception) (0xe000ed14u + (uint32_t)(exception))
#define SCB_CPACR 0xe000ed88u
#define DEMCR 0xe000edfcu
#define DWT_CTRL 0xe0001000u
#define DWT_CYCCNT 0xe0001004u

/* The lower one interrupts the higher one. */
enum { PRIORITY_MOTOR = 0, PRIORITY_TIME = 2, PRIORITY_BUS = 4, PRIORITY_BEAT = 8 };

enum {
    IRQ_ADC1_2 = 18,
    IRQ_USB_HP = 19,
    IRQ_USB_LP = 20,
    IRQ_FDCAN1_IT0 = 21,
    IRQ_FDCAN1_IT1 = 22,
    IRQ_I2C1_EV = 31,
    IRQ_I2C1_ER = 32,
    IRQ_I2C2_EV = 33,
    IRQ_I2C2_ER = 34,
    IRQ_SPI1 = 35,
    IRQ_SPI2 = 36,
    IRQ_USART1 = 37,
    IRQ_USART2 = 38,
    IRQ_USART3 = 39,
    IRQ_SPI3 = 51,
    IRQ_UART4 = 52,
    IRQ_TIM7 = 55,
    IRQ_LPUART1 = 91,
    IRQ_I2C3_EV = 92,
    IRQ_I2C3_ER = 93,
};
void irq_enable(int irq, uint32_t priority);

/* Cycles since the start; goes on while the core sleeps, wraps around. */
uint32_t ticks(void);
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

/* Switches the clock of a timer on and returns its address. */
uint32_t timer_on(uint8_t timer);
/* The same, and everything in it as after a reset. */
uint32_t timer_fresh(uint8_t timer);

/* ------------------------------------------------------------- converters */

#define ADC1 0x50000000u
#define ADC2 0x50000100u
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
#define ADRDY BIT(0)
#define EOC BIT(2)
#define JEOS BIT(6)
#define ADEN BIT(0)
#define ADSTART BIT(2)
#define JADSTART BIT(3)
#define JADSTP BIT(5)

/* Their clock is that of the buses divided by 4, 42.5 MHz: RM 21.4.3 allows 60 at the most, and in
 * step with the bus a trigger always takes the same time. A conversion to 12 bits lasts 12.5
 * of these cycles behind the sampling time (RM 21.4.16). */
#define ADC_DIVIDER 4
/* Codes of sampling times, RM 21.7.6, and 2 * (time + 12.5) */
enum { SAMPLE_12_5 = 2, SAMPLE_47_5 = 4, SAMPLE_247_5 = 6 };
#define ADC_BUS_CYCLES(halves) ((halves) * ADC_DIVIDER / 2)
#define ADC_INPUT_CYCLES ADC_BUS_CYCLES(2 * 47 + 1 + 25)
#define ADC_CURRENT_CYCLES ADC_BUS_CYCLES(2 * 12 + 1 + 25)

/* Starts both converters, once. */
void adc_on(void);
/* The channel of ADC1 or ADC2 that reaches a pin; 0 for none. */
uint32_t adc_channel(uint32_t adc, hal_pin pin);
/* Sampling time of a channel; nothing may be converting. */
void adc_sampling(uint32_t adc, uint32_t channel, uint32_t code);

#endif
