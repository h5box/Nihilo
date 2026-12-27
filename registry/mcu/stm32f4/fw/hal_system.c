/* hal_system.c - time, sleep, pins, and why the chip has started, for the STM32F4 and its relatives. RM is RM0090
 * Rev 23, DS the datasheet of the STM32F405, DS8626 Rev 12. */
#include "hal_timer.h"
#include <stm32.h>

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
static uint32_t since_zero(void) {
    uint32_t left = io_get(SYST_CVR);
    return left ? PER_MS - left : 0;
}

/* Milliseconds, and the cycles of the one that runs. COUNTFLAG says that the counter has got to 0 since
 * somebody asked last, and forgets it (Armv7-M, B3.3.3): so it does not matter who looks first,
 * SysTick_Handler() or somebody who interrupts it. Somebody has to look in every millisecond. */
uint32_t time_now(uint32_t *cycles) {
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

void stand_still(void (*during)(uint32_t), uint32_t argument) {
    uint32_t old = io_irq_off(), before, after;
    uint32_t first = time_now(&before), start = hal_cycles();
    during(argument);
    uint32_t lasted = hal_cycles() - start, last = time_now(&after);
    /* The counters are not read in the same moment, so this is rounded. */
    milliseconds += (before + lasted + PER_MS / 2 - after) / PER_MS - (last - first);
    io_irq_restore(old);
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
    return time_now(&cycles);
}

uint32_t hal_micros(void) {
    uint32_t cycles, ms = time_now(&cycles);
    return ms * 1000 + cycles / PER_US;
}

uint32_t ticks(void) {
    uint32_t cycles, ms = time_now(&cycles);
    return ms * PER_MS + cycles;
}

uint32_t hal_cycles(void) {
    return io_get(DWT_CYCCNT);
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
    pin_set(to.pin, MODE_FUNCTION, output == OPEN_DRAIN, (uint32_t)pull, SIGNAL_DRIVE);
    io_irq_restore(old);
}

/* ------------------------------------------------------------------ start */

static hal_reset_cause reset_cause;

/* RM 7.3.21. Every reset pulls NRST, so its flag alone means that somebody else did. */
static hal_reset_cause find_cause(void) {
    uint32_t flags = io_get(RCC_CSR);
    io_put(RCC_CSR, BIT(24)); /* the next one shall not find them */
    if (flags & BIT(27))
        return HAL_RESET_POWER;
    if (flags & (BIT(29) | BIT(30)))
        return HAL_RESET_WATCHDOG;
    if (flags & BIT(28))
        return HAL_RESET_SOFTWARE;
    return HAL_RESET_PIN;
}

hal_reset_cause hal_reset_reason(void) {
    return reset_cause;
}

void hal_init(void) {
    io_set(DEMCR, BIT(24)); /* the counter of hal_cycles() */
    io_put(DWT_CYCCNT, 0);
    io_put(DWT_CTRL, 1);
    clocks_on(RCC_AHB1ENR, PORT_CLOCKS);
    reset_cause = find_cause();
    start_clock();
    io_put8(SCB_SHPR(EXCEPTION_SYSTICK), FIRST_TIME << 4);
    io_put(SYST_RVR, PER_MS - 1);
    io_put(SYST_CVR, 0);
    milliseconds = HAL_BEGINS_MS;
    io_put(SYST_CSR, TICK_ON);
}
