/* hal_system.c - clocks, time, sleep, pins, the watchdog, and why the chip has started, for the RP2350. DS is
 * its datasheet. */
#include "board.h"
#include "hal_timer.h"
#include "rp2350.h"

/* ------------------------------------------------------------------- time */

/* TIMER0 counts microseconds, 64 bits of them; its first alarm ends sleeps. */
#define IRQ_TIMER0_0 0

static uint64_t microseconds(void) {
    for (uint32_t high = io_get(TIMER_RAWH(TIMER0)), before;;) {
        uint32_t low = io_get(TIMER_RAWL(TIMER0));
        before = high;
        high = io_get(TIMER_RAWH(TIMER0));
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
    return HAL_BEGINS_MS * 1000 + io_get(TIMER_RAWL(TIMER0));
}

uint32_t hal_cycles(void) {
    return io_get(DWT_CYCCNT);
}

uint32_t hal_cycles_hertz(void) {
    return HERTZ;
}

void hal_delay_us(uint32_t us) {
    /* One more, for the one that runs has begun already. */
    for (uint32_t start = hal_micros(); hal_micros() - start <= us;) {
    }
}

bool turns(uint32_t address, uint32_t mask, uint32_t value, uint32_t us) {
    for (uint32_t start = hal_cycles(); (io_get(address) & mask) != value;)
        if (hal_cycles() - start > us * PER_US)
            return (io_get(address) & mask) == value; /* an interrupt may have taken the time */
    return true;
}

void TIMER0_IRQ_0_IRQHandler(void);
void TIMER0_IRQ_0_IRQHandler(void) {
    io_put(TIMER_INTR(TIMER0), 1);
    io_barrier();
}

/* Sleeps for so many microseconds, 2 at least, unless an interrupt comes first. An alarm fires when it equals the
 * time, so interrupts are off while it is set ahead, and they only come back once the core has slept. */
static void nap(uint32_t us) {
    uint32_t old = io_irq_off();
    io_put(TIMER_ALARM(TIMER0, 0), io_get(TIMER_RAWL(TIMER0)) + us); /* that of the timer, not hal_micros() */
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

/* PADS_BANK0_GPIOn, DS 9.11.3 */
#define PAD_ISO BIT(8)
#define PAD_OD BIT(7)
#define PAD_IE BIT(6)
#define PAD_12MA (3u << 4)
#define PAD_SCHMITT BIT(1)
enum { FUNCTION_SIO = 5, FUNCTION_NONE = 31 };

/* Outputs whose high level is that of a resistor outside */
static uint32_t open_drain;

/* DS 9.7: the pad follows its new settings once all of them stand and ISO is cleared. */
void pin_function(hal_pin pin, uint32_t function, uint32_t pull) {
    io_put(PADS_GPIO(pin), PAD_ISO | PAD_IE | PAD_12MA | PAD_SCHMITT | pull);
    io_put(IO_CTRL(pin), function);
    io_clear(PADS_GPIO(pin), PAD_ISO);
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
/* DS 7.4: all that PSM resets but the ring oscillator and the crystal's */
#define DOG_RESETS (0x1ffffffu & ~(BIT(2) | BIT(3)))
#define DOG_MOST 0xffffffu

static uint32_t dog_load;

void hal_watchdog_start(uint32_t ms) {
    dog_load = ms > DOG_MOST / 1000 ? DOG_MOST : ms ? ms * 1000 : 1000;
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
    if (io_get(NVIC_ISER(IRQ_TIMER0_0)) & BIT(IRQ_TIMER0_0 % 32))
        return reset_cause;
    uint32_t reason = io_get(WATCHDOG_REASON), mark = io_get(WATCHDOG_SCRATCH(3));
    io_put(WATCHDOG_SCRATCH(3), STARTED);
    if (reason)
        return reason & 2 ? HAL_RESET_SOFTWARE : HAL_RESET_WATCHDOG;
    if (mark == STARTED)
        return HAL_RESET_SOFTWARE;
    return io_get(POWMAN_CHIP_RESET) & BIT(18) ? HAL_RESET_PIN : HAL_RESET_POWER;
}

hal_reset_cause hal_reset_reason(void) {
    return reset_cause;
}

void irq_enable(int irq, uint32_t priority) {
    uint32_t shift = 8 * ((uint32_t)irq % 4) + 4, old = io_irq_off();
    io_put(NVIC_IPR(irq), (io_get(NVIC_IPR(irq)) & ~(15u << shift)) | priority << shift);
    io_put(NVIC_ISER(irq), BIT(irq % 32));
    io_irq_restore(old);
}

void block_on(int reset) {
    io_clear(RESETS_RESET, BIT(reset));
    if (!turns(RESETS_DONE, BIT(reset), BIT(reset), 1000))
        io_give_up();
}

#define CRYSTAL BOARD_CHIP_CRYSTAL_HERTZ
_Static_assert(CRYSTAL == 12000000 || CRYSTAL == 15000000 || CRYSTAL == 20000000 || CRYSTAL == 25000000 ||
                   CRYSTAL == 30000000,
               "the drivers need a crystal of 12, 15, 20, 25 or 30 MHz at XIN: `crystal 12MHz` in the source");
/* DS 8.2.8: the range of the crystal */
#define XOSC_RANGE (CRYSTAL <= 15000000 ? 0xaa0u : 0xaa1u)

/* DS 8.6.4: first the dividers and the oscillator of the PLL, and once that has locked its output. */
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

/* DS 8.1.3.2: a clock without a switch that leaves out glitches is stopped while it gets another source. */
static void clock_from(int clock, uint32_t source) {
    enum { ENABLE = BIT(11), ENABLED = BIT(28) };
    io_clear(CLOCKS_CTRL(clock), ENABLE);
    if (!turns(CLOCKS_CTRL(clock), ENABLED, 0, 1000))
        io_give_up();
    io_put(CLOCKS_CTRL(clock), source << 5);
    io_put(CLOCKS_DIV(clock), BIT(16));
    io_put(CLOCKS_CTRL(clock), source << 5 | ENABLE);
}

/* The two clocks that always run change over to `from` once that runs, and say so. */
static void clock_switch(int clock, uint32_t from) {
    io_change(CLOCKS_CTRL(clock), 3, from);
    if (!turns(CLOCKS_SELECTED(clock), BIT(from), BIT(from), 1000))
        io_give_up();
}

/* The program may be entered with everything running, after a crash; so all goes back to the oscillators before
 * the PLLs are touched. The regulator gives 1.1 V, which is enough for 150 MHz (DS table 1689). */
static void start_clock(void) {
    io_put(CLOCKS_RESUS_CTRL, 0);
    io_put(XOSC_CTRL, 0xfabu << 12 | XOSC_RANGE);
    if (!turns(XOSC_STATUS, BIT(31), BIT(31), 100000))
        io_give_up();
    clock_switch(CLK_REF, 0);
    clock_switch(CLK_SYS, 0);
    clock_switch(CLK_REF, 2);
    io_put(CLOCKS_DIV(CLK_REF), BIT(16));
    pll_start(PLL_SYS, RESET_PLL_SYS, 1500000000 / CRYSTAL, 5, 2);
    pll_start(PLL_USB, RESET_PLL_USB, 1200000000 / CRYSTAL, 5, 5);
    io_change(CLOCKS_CTRL(CLK_SYS), 7u << 5, 0); /* PLL_SYS */
    io_put(CLOCKS_DIV(CLK_SYS), BIT(16));
    clock_switch(CLK_SYS, 1);
    clock_from(CLK_PERI, 0); /* clk_sys */
    clock_from(CLK_USB, 0);  /* PLL_USB */
    clock_from(CLK_ADC, 0);
    for (int n = TICK_TIMER0; n <= TICK_WATCHDOG; n++) {
        io_put(TICKS(n) + 4, CRYSTAL / 1000000);
        io_put(TICKS(n), 1);
    }
}

void hal_init(void) {
    io_put(DEMCR, io_get(DEMCR) | BIT(24)); /* the counter of hal_cycles() */
    io_put(DWT_CYCCNT, 0);
    io_put(DWT_CTRL, io_get(DWT_CTRL) | 1);
    /* What this program uses, as after a reset of the chip */
    io_set(RESETS_RESET, BIT(RESET_ADC) | BIT(RESET_IO_BANK0) | BIT(RESET_PADS_BANK0) | BIT(RESET_PWM) |
                             BIT(RESET_TIMER0) | BIT(RESET_TIMER1) | BIT(RESET_UART0) | BIT(RESET_UART1) |
                             BIT(RESET_USBCTRL));
    reset_cause = find_cause();
    start_clock();
    block_on(RESET_IO_BANK0);
    block_on(RESET_PADS_BANK0);
    /* A pin begins with a resistor to ground, which would pull at what the converter measures until its first reading,
     * and at the other channels through what is between them. */
    for (hal_pin pin = HAL_GPIO26; pin <= HAL_GPIO29; pin++)
        hal_pin_mode(pin, HAL_ANALOG);
    block_on(RESET_TIMER0);
    io_put(TIMER_INTE(TIMER0), 1);
    irq_enable(IRQ_TIMER0_0, FIRST_TIME);
}
