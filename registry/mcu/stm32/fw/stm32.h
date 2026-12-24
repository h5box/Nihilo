/* stm32.h - what the drivers of this package share, and not for programs: registers of the clocks, the
 * pins and the core, and the order of the interrupts. RM is RM0440 Rev 8. */
#ifndef STM32_H
#define STM32_H

#include "hal.h"

#define REG(address) (*(volatile uint32_t *)(address))
#define REG8(address) (*(volatile uint8_t *)(address))
#define REG16(address) (*(volatile uint16_t *)(address))
#define BIT(n) (1u << (n))
#define COUNT(array) (sizeof(array) / sizeof *(array))

/* HCLK, and the clock of both buses and of all peripherals that no driver gives another one */
#define HERTZ 170000000u
#define PER_US (HERTZ / 1000000)
#define PER_MS (HERTZ / 1000)

#define RCC_CR REG(0x40021000)
#define HSEON BIT(16)
#define HSERDY BIT(17)
#define PLLON BIT(24)
#define PLLRDY BIT(25)
#define RCC_CFGR REG(0x40021008)
#define SW_PLL 3u
#define SWS 0xcu
#define HPRE_2 (8u << 4)
#define RCC_PLLCFGR REG(0x4002100c)
#define PLLREN BIT(24)
#define RCC_AHB1ENR REG(0x40021048)
#define RCC_AHB2ENR REG(0x4002104c)
#define RCC_APB1ENR1 REG(0x40021058)
#define RCC_APB1ENR2 REG(0x4002105c)
#define RCC_APB2ENR REG(0x40021060)
#define RCC_CCIPR REG(0x40021088)
#define RCC_CSR REG(0x40021094)
#define FLASH_ACR REG(0x40022000)
#define PWR_CR3 REG(0x40007008)
#define PWR_SR2 REG(0x40007014)
#define PWR_CR5 REG(0x40007080)

typedef struct {
    volatile uint32_t moder, otyper, ospeedr, pupdr, idr, odr, bsrr, lckr, afr[2], brr;
} gpio;
#define PORT(pin) ((gpio *)(0x48000000 + ((pin) >> 4 << 10)))

/* The core: Arm v7-M Architecture Reference Manual, B3 and C1.6 */
#define STK_CTRL REG(0xe000e010)
#define STK_LOAD REG(0xe000e014)
#define STK_VAL REG(0xe000e018)
#define NVIC_ISER(irq) REG(0xe000e100 + 4 * ((irq) >> 5))
#define NVIC_IPR(irq) REG8(0xe000e400 + (irq))
#define SCB_ICSR REG(0xe000ed04)
#define PENDSTSET BIT(26)
#define SCB_AIRCR REG(0xe000ed0c)
#define SYSRESETREQ (0x05fau << 16 | BIT(2))
#define SCB_SHPR(exception) REG8(0xe000ed18 + (exception) - 4)
#define SCB_CPACR REG(0xe000ed88)
#define DEMCR REG(0xe000edfc)
#define TRCENA BIT(24)
#define DWT_CTRL REG(0xe0001000)
#define DWT_CYCCNT REG(0xe0001004)

/* Who interrupts whom: the lower number goes first. The chip has sixteen. */
enum { FIRST_MOTOR = 0, FIRST_TIME = 1, FIRST_BUSES = 2, FIRST_BEAT = 4 };

static inline void irq_enable(int irq, int priority) {
    NVIC_IPR(irq) = (uint8_t)(priority << 4);
    NVIC_ISER(irq) = BIT(irq & 31);
}

/* Interrupts off, and as they were before. Those of a motor too, so only for a few cycles. */
static inline uint32_t irqs_off(void) {
    uint32_t mask;
    __asm__ volatile("mrs %0, primask\n cpsid i" : "=r"(mask) : : "memory");
    return mask;
}
static inline void irqs_back(uint32_t mask) {
    __asm__ volatile("msr primask, %0" : : "r"(mask) : "memory");
}

/* Sleeps unless *ready has become true; whoever sets it does so in an interrupt. An interrupt that
 * is masked ends the sleep all the same, so none can come between the question and the sleep. */
static inline void sleep_until(const volatile bool *ready) {
    while (!*ready) {
        uint32_t mask = irqs_off();
        if (!*ready)
            __asm__ volatile("wfi" : : : "memory");
        irqs_back(mask);
    }
}

/* Cycles of HCLK; stands still while the core sleeps. */
static inline uint32_t cycles(void) {
    return DWT_CYCCNT;
}
static inline void wait_cycles(uint32_t since, uint32_t n) {
    while (cycles() - since < n) {
    }
}
static inline uint32_t cycles_of_ns(uint32_t ns) {
    return (uint32_t)(((uint64_t)ns * PER_US + 999) / 1000);
}

/* hal_pins.c: a pin for a signal of a peripheral. `pull` is 0 for none, 1 up, 2 down. */
enum { PUSH_PULL = 0, OPEN_DRAIN = 1 };
enum { NO_PULL, PULL_UP, PULL_DOWN };
void pin_signal(hal_signal to, int output, int pull);

#endif
