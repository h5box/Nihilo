/* hal_system.c - clocks, time, sleep, pins, and why the chip has started. RM is RM0440 Rev 8, DS the
 * datasheet of the STM32G431, DS12589 Rev 6; for the STM32G031 it is RM0444 Rev 6 and DS12992 Rev 4. */
#include "board.h"
#include "hal_timer.h"
#include "stm32.h"

/* ------------------------------------------------------------------- time */

/* SysTick counts down through the cycles of a millisecond, also while the core sleeps. */
#define TICK_ON 7u /* with its interrupt, from the clock of the core */
#define COUNTFLAG BIT(16)
#define EXCEPTION_SYSTICK 15

/* What hal_millis() says at the start. `nihilo sim --wrap` begins shortly before the count is full, which takes 49 days
 * otherwise. */
#ifndef HAL_BEGINS_MS
#define HAL_BEGINS_MS 0u
#endif
static uint32_t milliseconds;

/* Cycles since the counter was at 0 last */
static inline uint32_t since_zero(void) {
    uint32_t left = io_get(SYST_CVR);
    return left ? PER_MS - left : 0;
}

/* Milliseconds, and the cycles of the one that runs. COUNTFLAG says that the counter has got to 0 since
 * somebody asked last, and forgets it (Armv7-M, B3.3.3): so it does not matter who looks first,
 * SysTick_Handler() or somebody who interrupts it. Somebody has to look in every millisecond. */
static inline uint32_t now(uint32_t *cycles) {
    uint32_t old = io_irq_off();
    *cycles = since_zero();
    if (io_get(SYST_CSR) & COUNTFLAG) {
        milliseconds++;
        *cycles = since_zero();
    }
    uint32_t ms = milliseconds;
    io_irq_restore(old);
    return ms;
}

#ifdef STM32G031
/* In RAM, for the core waits as soon as it needs something from a flash that is busy: the milliseconds
 * are counted here. */
__attribute__((section(".ramcode"), noinline)) static uint32_t counted(uint32_t address, uint32_t bits, uint32_t busy,
                                                                       uint32_t mask) {
    uint32_t ms = 0;
    io_put(address, bits);
    while (io_get(busy) & mask)
        ms += io_get(SYST_CSR) >> 16 & 1;
    return ms;
}

void without_flash(uint32_t address, uint32_t bits, uint32_t busy, uint32_t mask) {
    uint32_t old = io_irq_off(), cycles;
    bits |= io_get(address);
    now(&cycles);
    milliseconds += counted(address, bits, busy, mask);
    io_irq_restore(old);
}
#else
void stand_still(void (*during)(uint32_t), uint32_t argument) {
    uint32_t old = io_irq_off(), before, after;
    uint32_t first = now(&before), start = hal_cycles();
    during(argument);
    uint32_t lasted = hal_cycles() - start, last = now(&after);
    /* The counters are not read in the same moment, so this is rounded. */
    milliseconds += (before + lasted + PER_MS / 2 - after) / PER_MS - (last - first);
    io_irq_restore(old);
}
#endif

uint32_t time_now(uint32_t *cycles) {
    return now(cycles);
}
void time_set(uint32_t ms) {
    io_put(SYST_CVR, 0); /* and COUNTFLAG */
    milliseconds = ms;
}

void SysTick_Handler(void);
void SysTick_Handler(void) {
    hal_millis();
}

uint32_t hal_millis(void) {
    uint32_t cycles;
    return now(&cycles);
}

uint32_t hal_micros(void) {
    uint32_t cycles, ms = now(&cycles);
    return ms * 1000 + cycles / PER_US;
}

IN_RAM uint32_t ticks(void) {
    uint32_t cycles, ms = now(&cycles);
    return ms * PER_MS + cycles;
}

uint32_t hal_cycles(void) {
    return cycles();
}

uint32_t hal_cycles_hertz(void) {
    return HERTZ;
}

void hal_delay_us(uint32_t us) {
    const uint32_t most = 1u << 23; /* us that the counter can tell apart */
    for (uint32_t start = hal_cycles(), part; us; us -= part, start += part * PER_US) {
        part = us < most ? us : most;
        while (hal_cycles() - start < part * PER_US) {
        }
    }
}

bool turns(uint32_t address, uint32_t mask, uint32_t value, uint32_t us) {
    for (uint32_t start = hal_cycles(); (io_get(address) & mask) != value;)
        if (hal_cycles() - start > us * PER_US)
            return (io_get(address) & mask) == value; /* an interrupt may have taken the time */
    return true;
}

void hal_idle(void) {
    io_sleep();
}

void hal_sleep_ms(uint32_t ms) {
    if (!ms)
        return;
    for (uint32_t start = hal_millis(); hal_millis() - start <= ms;)
        hal_idle();
}

/* ------------------------------------------------------------------- pins */

/* Two bits of a register belong to each pin. Interrupts change other pins of the port. */
static void two_bits(uint32_t address, hal_pin pin, uint32_t value) {
    uint32_t shift = 2 * (pin & 15u);
    io_change(address, 3u << shift, value << shift);
}

enum { MODE_INPUT, MODE_OUTPUT, MODE_FUNCTION, MODE_ANALOG };

static void pin_set(hal_pin pin, uint32_t mode, bool open_drain, uint32_t pull, uint32_t slew) {
    two_bits(GPIO_OSPEEDR(pin), pin, slew);
    two_bits(GPIO_PUPDR(pin), pin, pull);
    io_change(GPIO_OTYPER(pin), MASK_OF(pin), open_drain ? MASK_OF(pin) : 0);
    two_bits(GPIO_MODER(pin), pin, mode);
}

void hal_pin_mode(hal_pin pin, hal_mode mode) {
    uint32_t pull = mode == HAL_IN_PULLUP ? PULL_UP : mode == HAL_IN_PULLDOWN ? PULL_DOWN : NO_PULL;
    uint32_t as = mode == HAL_ANALOG                              ? MODE_ANALOG
                  : mode == HAL_OUT || mode == HAL_OUT_OPEN_DRAIN ? MODE_OUTPUT
                                                                  : MODE_INPUT;
    uint32_t old = io_irq_off();
    pin_set(pin, as, mode == HAL_OUT_OPEN_DRAIN, pull, 0);
    io_irq_restore(old);
}

void hal_pin_write(hal_pin pin, bool high) {
    io_put(GPIO_BSRR(pin), high ? MASK_OF(pin) : MASK_OF(pin) << 16);
}

bool hal_pin_read(hal_pin pin) {
    return io_get(GPIO_IDR(pin)) & MASK_OF(pin);
}

void pin_signal(hal_signal to, int output, int pull) {
    if (to.pin == HAL_NO_PIN)
        return;
    uint32_t shift = 4 * (to.pin & 7u), old = io_irq_off();
    io_change(GPIO_AFR(to.pin), 15u << shift, (uint32_t)to.function << shift);
    /* Speed 2 follows 50 MHz at 50 pF and 100 MHz at 10 pF (DS table 55). */
    pin_set(to.pin, MODE_FUNCTION, output == OPEN_DRAIN, (uint32_t)pull, 2);
    io_irq_restore(old);
}

/* ------------------------------------------------------------------ start */

static hal_reset_cause reset_cause;

/* RM 7.4.30, RM0444 5.4.23. Every reset pulls NRST, so its flag alone means that somebody else did. */
static hal_reset_cause find_cause(void) {
    uint32_t flags = io_get(RCC_CSR);
    io_put(RCC_CSR, BIT(23)); /* the next one shall not find them */
    if (flags & BIT(27))
        return HAL_RESET_POWER;
    if (flags & (BIT(29) | BIT(30)))
        return HAL_RESET_WATCHDOG;
    if (flags & BIT(28))
        return HAL_RESET_SOFTWARE;
    /* None at all: a program that calls hal_init() once more has not started again. */
    return flags & BIT(26) ? HAL_RESET_PIN : reset_cause;
}

hal_reset_cause hal_reset_reason(void) {
    return reset_cause;
}

#ifdef STM32G031
#define SW_PLL 2u
#define SWS (7u << 3)

/* RM0444 table 13: two wait states above 48 MHz. The PLL makes 128 MHz of half the internal oscillator, for of
 * all of it, 16 MHz, it could get more than the 16 MHz it bears (DS12992 table 43); and half of that is SYSCLK. The
 * package has no pins for a crystal of its own. */
void start_clock(void) {
    io_change(FLASH_ACR, 7, BIT(8) | BIT(9) | 2); /* the prefetch and the cache */
    if (!turns(FLASH_ACR, 7, 2, 1000))
        io_give_up();
    io_put(RCC_PLLCFGR, 2 | 1u << 4 | (2 * HERTZ / 8000000) << 8 | BIT(28) | 1u << 29);
    io_set(RCC_CR, BIT(24));
    if (!turns(RCC_CR, BIT(25), BIT(25), 1000))
        io_give_up();
    io_put(RCC_CFGR, SW_PLL);
    if (!turns(RCC_CFGR, SWS, SW_PLL << 3, 1000))
        io_give_up();
}

/* The counter of the time counts from the start on, though slower until the clock is there. */
static void start_blocks(void) {
    io_put(SYST_RVR, PER_MS - 1);
    io_put(SYST_CVR, 0);
    io_put(SYST_CSR, TICK_ON & ~2u);
    io_set(RCC_IOPENR, 0x2f); /* all ports */
    io_set(RCC_APB2ENR, BIT(0));
    io_set(RCC_APB1ENR1, BIT(28));
    io_get(RCC_APB1ENR1);
}
#else
#define HPRE_2 (8u << 4)
#define SW_PLL 3u
#define SWS 0xcu

/* The PLL makes 340 MHz, and half of it is SYSCLK. Its input behind the divider is 4 or 5 MHz, for the
 * rate has to be a whole multiple. */
#if BOARD_CHIP_HSE_HERTZ
#define PLL_SOURCE 3u
#define PLL_IN BOARD_CHIP_HSE_HERTZ
#else
#define PLL_SOURCE 2u
#define PLL_IN 16000000
#endif
#define PLL_STEP (PLL_IN % 4000000 == 0 ? 4000000 : 5000000)
_Static_assert(PLL_IN % PLL_STEP == 0 && PLL_IN / PLL_STEP <= 16 && PLL_IN >= 4000000 && PLL_IN <= 48000000,
               "the crystal has to be a multiple of 4 or 5 MHz up to 48 MHz");

/* RM 6.1.5: above 150 MHz the regulator needs its boost mode, the flash four wait states (table 29), and
 * the core a microsecond at half the frequency after the switch. */
void start_clock(void) {
    io_put(PWR_CR5, 0);                     /* R1MODE */
    io_put(FLASH_ACR, BIT(18) | 0x700 | 4); /* DBG_SWEN: without it no debugger reaches the chip any more */
    if (!turns(PWR_SR2, BIT(10), 0, 1000) || !turns(FLASH_ACR, 15, 4, 1000))
        io_give_up();
#if BOARD_CHIP_HSE_HERTZ
    io_set(RCC_CR, BIT(16)); /* a crystal takes some ms */
    if (!turns(RCC_CR, BIT(17), BIT(17), 100000))
        io_give_up(); /* CAN would not work, and nobody would know why */
    /* RM 7.2.9: if it stops, the timers of motors get a break and the core an NMI, which starts the program anew.
     * Else the trip input of hal_motor.h, whose filter needs a clock, would stop with it (RM 28.3.18). */
    io_set(RCC_CR, BIT(19));
#endif
    io_put(RCC_PLLCFGR, PLL_SOURCE | (PLL_IN / PLL_STEP - 1) << 4 | (2 * HERTZ / PLL_STEP) << 8 | BIT(24));
    io_set(RCC_CR, BIT(24));
    if (!turns(RCC_CR, BIT(25), BIT(25), 1000))
        io_give_up();
    io_put(RCC_CFGR, HPRE_2 | SW_PLL);
    if (!turns(RCC_CFGR, SWS, SW_PLL << 2, 1000))
        io_give_up();
    hal_delay_us(1); /* two, as the core still runs at half its speed */
    io_put(RCC_CFGR, SW_PLL);
}

static void start_blocks(void) {
    io_set(DEMCR, BIT(24)); /* the counter of hal_cycles() */
    io_put(DWT_CYCCNT, 0);
    io_put(DWT_CTRL, 1);
    io_set(RCC_AHB2ENR, 0x7f); /* all ports */
    io_set(RCC_APB2ENR, BIT(0));
    io_set(RCC_APB1ENR1, BIT(28));
    io_get(RCC_APB1ENR1);
    io_set(PWR_CR3, BIT(14)); /* RM 6.4.3: no pull-downs of USB-C at PB4 and PB6 */
}
#endif

void hal_init(void) {
    start_blocks();
    reset_cause = find_cause();
    start_clock();
    priority_put(SCB_SHPR(EXCEPTION_SYSTICK), EXCEPTION_SYSTICK, FIRST_TIME);
    io_put(SYST_RVR, PER_MS - 1);
    io_put(SYST_CVR, 0);
    milliseconds = HAL_BEGINS_MS;
    io_put(SYST_CSR, TICK_ON);
}
