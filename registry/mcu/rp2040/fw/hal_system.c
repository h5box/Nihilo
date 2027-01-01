/* hal_system.c - clocks, time, sleep, pins, the watchdog, and why the chip has started, for the RP2040. DS is
 * its datasheet. */
#include "board.h"
#include "hal_timer.h"
#include "rp2040.h"

/* ------------------------------------------------------------------- time */

/* TIMER counts microseconds, 64 bits of them; its first alarm ends sleeps. */
enum { IRQ_TIMER_0 = 0 };

static uint64_t microseconds(void) {
    for (uint32_t high = io_get(TIMER_RAWH), before;;) {
        uint32_t low = io_get(TIMER_RAWL);
        before = high;
        high = io_get(TIMER_RAWH);
        if (high == before)
            return (uint64_t)high << 32 | low;
    }
}

/* What hal_millis() says at the start. `nihilo sim --wrap` begins shortly before the count is full, which takes 49 days
 * otherwise. */
#ifndef HAL_BEGINS_MS
#define HAL_BEGINS_MS 0u
#endif

uint32_t hal_millis(void) {
    return HAL_BEGINS_MS + (uint32_t)(microseconds() / 1000);
}

uint32_t hal_micros(void) {
    return HAL_BEGINS_MS * 1000 + io_get(TIMER_RAWL);
}

/* An M0+ has no counter of cycles; SysTick counts down 24 bits of them. The upper bits come from TIMER, which the same
 * crystal drives: it says to a few hundred cycles which of the possible values it is. */
#define TICK_MASK 0xffffffu
static uint32_t tick_offset; /* of SysTick to the cycles that TIMER says */

static uint32_t ticks(void) {
    return ~io_get(SYST_CVR) & TICK_MASK;
}

uint32_t hal_cycles(void) {
    uint32_t old = io_irq_off();
    uint32_t about = io_get(TIMER_RAWL) * PER_US, exact = ticks() + tick_offset;
    io_irq_restore(old);
    return about + (uint32_t)((int32_t)((exact - about) << 8) >> 8);
}

uint32_t hal_cycles_hertz(void) {
    return HERTZ;
}

void hal_delay_us(uint32_t us) {
    /* One more, for the one that runs has begun already. */
    for (uint32_t start = hal_micros(); hal_micros() - start <= us;) {
    }
}

/* By SysTick alone, for TIMER does not run yet at the start: 134 ms at most. */
bool turns(uint32_t address, uint32_t mask, uint32_t value, uint32_t us) {
    for (uint32_t start = ticks(); (io_get(address) & mask) != value;)
        if (((ticks() - start) & TICK_MASK) > us * PER_US)
            return (io_get(address) & mask) == value; /* an interrupt may have taken the time */
    return true;
}

void TIMER_IRQ_0_IRQHandler(void);
void TIMER_IRQ_0_IRQHandler(void) {
    io_put(TIMER_INTR, 1);
    io_barrier();
}

/* Sleeps for so many microseconds, 2 at least, unless an interrupt comes first. An alarm fires when it equals the
 * time, so interrupts are off while it is set ahead, and they only come back once the core has slept. */
static void nap(uint32_t us) {
    uint32_t old = io_irq_off();
    io_put(TIMER_ALARM(0), io_get(TIMER_RAWL) + us); /* that of the timer, not hal_micros() */
    io_sleep();
    io_irq_restore(old);
}

void hal_idle(void) {
    nap(1000);
}

void hal_sleep_ms(uint32_t ms) {
    if (!ms)
        return;
    /* One more, for the microsecond that runs has begun already. */
    for (uint64_t end = microseconds() + (uint64_t)ms * 1000 + 1, now; (now = microseconds()) < end;)
        nap(end - now >= 1000 ? 1000 : end - now >= 2 ? (uint32_t)(end - now) : 2);
}

/* ------------------------------------------------------------------- pins */

/* PADS_BANK0_GPIOn, DS 2.19.6.3 */
#define PAD_OD BIT(7)
#define PAD_IE BIT(6)
#define PAD_12MA (3u << 4)
#define PAD_SCHMITT BIT(1)
enum { FUNCTION_SIO = 5, FUNCTION_NONE = 31 };

/* Outputs whose high level is that of a resistor outside */
static uint32_t open_drain;

void pin_function(hal_pin pin, uint32_t function, uint32_t pull) {
    io_put(PADS_GPIO(pin), PAD_IE | PAD_12MA | PAD_SCHMITT | pull);
    io_put(IO_CTRL(pin), function);
}

void hal_pin_mode(hal_pin pin, hal_mode mode) {
    uint32_t old = io_irq_off();
    open_drain = mode == HAL_OUT_OPEN_DRAIN ? open_drain | BIT(pin) : open_drain & ~BIT(pin);
    if (mode == HAL_ANALOG) {
        io_put(PADS_GPIO(pin), PAD_OD);
        io_put(IO_CTRL(pin), FUNCTION_NONE);
    } else {
        if (mode == HAL_OUT)
            io_put(SIO_GPIO_OE_SET, BIT(pin));
        else
            io_put(SIO_GPIO_OE_CLR, BIT(pin));
        if (mode == HAL_OUT_OPEN_DRAIN)
            io_put(SIO_GPIO_OUT_CLR, BIT(pin));
        pin_function(pin, FUNCTION_SIO,
                     mode == HAL_IN_PULLUP     ? PULL_UP
                     : mode == HAL_IN_PULLDOWN ? PULL_DOWN
                                               : NO_PULL);
    }
    io_irq_restore(old);
}

void hal_pin_write(hal_pin pin, bool high) {
    if (open_drain & BIT(pin))
        io_put(high ? SIO_GPIO_OE_CLR : SIO_GPIO_OE_SET, BIT(pin));
    else
        io_put(high ? SIO_GPIO_OUT_SET : SIO_GPIO_OUT_CLR, BIT(pin));
}

bool hal_pin_read(hal_pin pin) {
    return io_get(SIO_GPIO_IN) & BIT(pin);
}

/* --------------------------------------------------------------- watchdog */

#define DOG_ENABLE BIT(30)
/* DS 2.13.5: all that PSM resets but the ring oscillator and the crystal's */
#define DOG_RESETS (0x1ffffu & ~(BIT(0) | BIT(1)))
#define DOG_MOST 0xffffffu

static uint32_t dog_load;

void hal_watchdog_start(uint32_t ms) {
    /* It counts two for each tick, RP2040-E1. */
    dog_load = ms > DOG_MOST / 2000 ? DOG_MOST : ms ? ms * 2000 : 2000;
    io_put(PSM_WDSEL, DOG_RESETS);
    io_put(WATCHDOG_LOAD, dog_load);
    io_set(WATCHDOG_CTRL, DOG_ENABLE);
}

void hal_watchdog_feed(void) {
    if (dog_load)
        io_put(WATCHDOG_LOAD, dog_load);
}

/* ------------------------------------------------------------------ start */

static hal_reset_cause reset_cause;

#define STARTED 0x6e696869u /* in WATCHDOG_SCRATCH3, which a reset of the core alone leaves alone */

static hal_reset_cause find_cause(void) {
    /* A program that calls hal_init() once more has not started again: every start of the core switches off all
     * interrupts. */
    if (io_get(NVIC_ISER(IRQ_TIMER_0)) & BIT(IRQ_TIMER_0))
        return reset_cause;
    uint32_t reason = io_get(WATCHDOG_REASON), mark = io_get(WATCHDOG_SCRATCH(3));
    io_put(WATCHDOG_SCRATCH(3), STARTED);
    if (reason)
        return reason & 2 ? HAL_RESET_SOFTWARE : HAL_RESET_WATCHDOG;
    if (mark == STARTED)
        return HAL_RESET_SOFTWARE;
    return io_get(CHIP_RESET) & BIT(16) ? HAL_RESET_PIN : HAL_RESET_POWER;
}

hal_reset_cause hal_reset_reason(void) {
    return reset_cause;
}

void irq_enable(int irq, uint32_t priority) {
    uint32_t shift = 8 * ((uint32_t)irq % 4) + 6, old = io_irq_off();
    io_put(NVIC_IPR(irq), (io_get(NVIC_IPR(irq)) & ~(3u << shift)) | priority << shift);
    io_put(NVIC_ISER(irq), BIT(irq));
    io_irq_restore(old);
}

void block_on(int reset) {
    io_clear(RESETS_RESET, BIT(reset));
    if (!turns(RESETS_DONE, BIT(reset), BIT(reset), 1000))
        io_give_up();
}

#define CRYSTAL BOARD_CHIP_CRYSTAL_HERTZ
_Static_assert(CRYSTAL == 12000000, "the drivers need a crystal of 12 MHz at XIN: `crystal 12MHz` in the source");
#define XOSC_RANGE 0xaa0u /* DS 2.16.7: 1 to 15 MHz */

/* DS 2.18.2.1: first the dividers and the oscillator of the PLL, and once that has locked its output. */
static void pll_start(uint32_t pll, int reset, uint32_t feedback, uint32_t one, uint32_t two) {
    enum { CS = 0, PWR = 4, FBDIV = 8, PRIM = 12, PD = 1, POSTDIVPD = 8, VCOPD = 32 };
    io_set(RESETS_RESET, BIT(reset));
    block_on(reset);
    io_put(pll + CS, 1);
    io_put(pll + FBDIV, feedback);
    io_clear(pll + PWR, PD | VCOPD);
    if (!turns(pll + CS, BIT(31), BIT(31), 10000))
        io_give_up();
    io_put(pll + PRIM, one << 16 | two << 12);
    io_clear(pll + PWR, POSTDIVPD);
}

/* DS 2.15.3.2: a clock without a switch that leaves out glitches is stopped while it gets another source, for three of
 * its periods; the slowest is clk_rtc, which is left alone here. Both are far shorter than what is waited. */
static void clock_from(int clock, uint32_t source) {
    enum { ENABLE = BIT(11) };
    io_clear(CLOCKS_CTRL(clock), ENABLE);
    for (uint32_t start = ticks(); ((ticks() - start) & TICK_MASK) < 200;) {
    }
    io_put(CLOCKS_CTRL(clock), source << 5);
    if (clock != CLK_PERI)
        io_put(CLOCKS_DIV(clock), BIT(8));
    io_put(CLOCKS_CTRL(clock), source << 5 | ENABLE);
}

/* The two clocks that always run change over to `from` once that runs, and say so. */
static void clock_switch(int clock, uint32_t from) {
    io_change(CLOCKS_CTRL(clock), 3, from);
    if (!turns(CLOCKS_SELECTED(clock), BIT(from), BIT(from), 1000))
        io_give_up();
}

/* The program may be entered with everything running, after a crash; so all goes back to the oscillators before
 * the PLLs are touched. The regulator gives 1.1 V, at which 133 MHz are allowed. */
static void start_clock(void) {
    io_put(CLOCKS_RESUS_CTRL, 0);
    io_put(XOSC_CTRL, 0xfabu << 12 | XOSC_RANGE);
    if (!turns(XOSC_STATUS, BIT(31), BIT(31), 100000))
        io_give_up();
    clock_switch(CLK_REF, 0);
    clock_switch(CLK_SYS, 0);
    clock_switch(CLK_REF, 2);
    io_put(CLOCKS_DIV(CLK_REF), BIT(8));
    pll_start(PLL_SYS, RESET_PLL_SYS, 1500000000 / CRYSTAL, 6, 2);
    pll_start(PLL_USB, RESET_PLL_USB, 1200000000 / CRYSTAL, 5, 5);
    io_change(CLOCKS_CTRL(CLK_SYS), 7u << 5, 0); /* PLL_SYS */
    io_put(CLOCKS_DIV(CLK_SYS), BIT(8));
    clock_switch(CLK_SYS, 1);
    clock_from(CLK_PERI, 0); /* clk_sys */
    clock_from(CLK_USB, 0);  /* PLL_USB */
    clock_from(CLK_ADC, 0);
    /* DS 4.7.2: the watchdog makes the microseconds of TIMER as well. */
    io_put(WATCHDOG_TICK, BIT(9) | CRYSTAL / 1000000);
}

void hal_init(void) {
    io_put(SYST_CSR, 0);
    io_put(SYST_RVR, TICK_MASK);
    io_put(SYST_CVR, 0);
    io_put(SYST_CSR, 5); /* cycles of the core, no interrupt */
    /* What this program uses, as after a reset of the chip */
    io_set(RESETS_RESET, BIT(RESET_ADC) | BIT(RESET_IO_BANK0) | BIT(RESET_PADS_BANK0) | BIT(RESET_PWM) |
                             BIT(RESET_TIMER) | BIT(RESET_UART0) | BIT(RESET_UART1) | BIT(RESET_PIO0) |
                             BIT(RESET_PIO1) | BIT(RESET_USBCTRL));
    reset_cause = find_cause();
    start_clock();
    block_on(RESET_SYSINFO); /* usb_aborts() asks which silicon this is */
    block_on(RESET_IO_BANK0);
    block_on(RESET_PADS_BANK0);
    /* A pin begins with a resistor to ground, which would pull at what the converter measures until its first reading,
     * and at the other channels through what is between them. */
    for (hal_pin pin = HAL_GPIO26; pin <= HAL_GPIO29; pin++)
        hal_pin_mode(pin, HAL_ANALOG);
    block_on(RESET_TIMER);
    tick_offset = io_get(TIMER_RAWL) * PER_US - ticks();
    io_put(TIMER_INTE, 1);
    irq_enable(IRQ_TIMER_0, FIRST_TIME);
}
