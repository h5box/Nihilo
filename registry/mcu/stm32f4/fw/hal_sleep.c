/* hal_sleep.c - hal_sleep.h in the Stop mode. RM is RM0090 Rev 23, DS the datasheet of the STM32F405, DS8626 Rev 12.
 *
 * LSI goes on and drives RTC: its wake-up timer ends the sleep, and its calendar says how long that was. */
#include "hal_sleep.h"
#include "stm32.h"

#define PWR_CR 0x40007000u
#define PWREN BIT(28)
/* RM 5.4.1: LPDS and FPDS without PDDS, the regulator and the flash in their low-power modes */
#define PWR_STOP (BIT(0) | BIT(9))
#define PWR_MODES (3u | BIT(9))
#define DBP BIT(8)
#define LSION BIT(0)
#define LSIRDY BIT(1)
#define FROM_LSI (2u << 8)
#define RTCEN BIT(15)
#define BDRST BIT(16)
#define SCB_SCR 0xe000ed10u
#define SLEEPDEEP BIT(2)

#define RTC_TR 0x40002800u
#define RTC_SSR 0x40002808u
#define RTC_ISR 0x4000280cu
#define WUTWF BIT(2)
#define INITF BIT(6)
#define INIT BIT(7)
#define WUTF BIT(10)
#define RTC_PRER 0x40002810u
#define RTC_WUTR 0x40002814u
#define RTC_CR 0x40002818u
#define BYPSHAD BIT(5)
#define WUTE BIT(10)
#define WUTIE BIT(14)
#define RTC_WPR 0x40002824u

#define RCC_BDCR 0x40023870u
#define EXTI_IMR 0x40013c00u
#define EXTI_EMR 0x40013c04u
#define EXTI_RTSR 0x40013c08u
#define EXTI_FTSR 0x40013c0cu
#define EXTI_PR 0x40013c14u
#define SYSCFG_EXTICR(line) (0x40013808u + (line) / 4 * 4)
#define LINE_RTC BIT(22)

static uint32_t wake_pins; /* by their lines */

static uint32_t pins_changed(void) {
    return io_get(EXTI_PR) & wake_pins;
}

static void pins_forget(uint32_t lines) {
    io_put(EXTI_PR, lines);
}

/* ------------------------------------------------------------- the slow clock */

/* RTC_SSR counts down through a day's 86400 "seconds" of so many steps, each four periods of LSI. */
#define STEPS 8192u
#define DAY (86400u * STEPS)

static void rtc_wait(uint32_t mask, uint32_t value) {
    if (!turns(RTC_ISR, mask, value, 1000))
        io_give_up();
}

static void rtc_start(void) {
    clocks_on(RCC_APB1ENR, PWREN);
    io_set(PWR_CR, DBP);
    io_set(RCC_CSR, LSION);
    if (!turns(RCC_CSR, LSIRDY, LSIRDY, 1000))
        io_give_up();
    io_put(RCC_BDCR, BDRST); /* RTC takes another clock only then. */
    io_put(RCC_BDCR, 0);
    io_put(RCC_BDCR, FROM_LSI | RTCEN);
    io_put(RTC_WPR, 0xca);
    io_put(RTC_WPR, 0x53);
    io_put(RTC_ISR, INIT);
    rtc_wait(INITF, INITF);
    io_put(RTC_PRER, 0x7fu << 16 | (STEPS - 1)); /* RM 26.6.5: one after the other */
    io_put(RTC_PRER, 3u << 16 | (STEPS - 1));
    io_put(RTC_CR, BYPSHAD);
    io_put(RTC_ISR, 0);
}

static uint32_t decimal(uint32_t two) {
    return (two >> 4 & 7) * 10 + (two & 15);
}

/* Steps since midnight. The two registers belong together if no step came between. */
static uint32_t rtc_now(void) {
    uint32_t left, time;
    do {
        left = io_get(RTC_SSR);
        time = io_get(RTC_TR);
    } while (io_get(RTC_SSR) != left);
    return ((decimal(time >> 16) * 60 + decimal(time >> 8)) * 60 + decimal(time)) * STEPS + STEPS - 1 - left;
}

/* Steps since *then, which becomes now; less than a day */
static uint64_t rtc_since(uint32_t *then) {
    uint32_t now = rtc_now(), steps = (now + DAY - *then) % DAY;
    *then = now;
    return steps;
}

static uint32_t next_step(void) {
    uint32_t was = io_get(RTC_SSR);
    while (io_get(RTC_SSR) == was) {
    }
    return ticks();
}

/* LSI has 17 to 47 kHz (DS table 35) and follows the temperature: so many cycles of HCLK take 16 steps, which
 * are 1.4 to 3.8 ms. */
static uint32_t rtc_measure(void) {
    uint32_t start = next_step(), end = start;
    for (int i = 0; i < 16; i++)
        end = next_step();
    return end - start;
}

/* Until the timer runs out after so many steps or a little more, or a pin changes */
static void rtc_sleep(uint32_t steps) {
    /* 3: it counts half steps; 0: four at a time */
    bool fine = steps <= 0x8000;
    uint32_t count = fine ? 2 * steps : steps / 4 + 1;
    io_clear(RTC_CR, WUTE | WUTIE); /* the code only once WUTWF says so */
    rtc_wait(WUTWF, WUTWF);
    io_put(RTC_ISR, ~(WUTF | INIT)); /* the others stay when written 1 */
    io_put(EXTI_PR, LINE_RTC);
    io_put(RTC_WUTR, count < 0x10000 ? count - 1 : 0xffff);
    io_put(RTC_CR, BYPSHAD | WUTIE | WUTE | (fine ? 3 : 0));
    while (!(io_get(RTC_ISR) & WUTF) && !pins_changed())
        io_wait();
}

/* ----------------------------------------------------------------- the sleep */

/* The converters draw a current also without a clock. The next reading starts them anew. */
static void converters_off(void) {
    if (!(io_get(RCC_APB2ENR) & BIT(8)) || io_get(ADC_JSQR(ADC1))) /* or hal_motor.h has set them up */
        return;
    io_set(RCC_APB2RSTR, BIT(8)); /* of all three */
    io_clear(RCC_APB2RSTR, BIT(8));
    uint32_t old = irqs_off();
    io_clear(RCC_APB2ENR, 7 * BIT(8));
    irqs_back(old);
}

uint32_t hal_sleep_deep(uint32_t ms) {
    static bool started;
    /* All in sixteenths of a cycle of HCLK, of which a step of RTC has `span` */
    static uint32_t left;   /* of a millisecond, which is not in hal_millis() yet */
    static uint64_t waking; /* how long the oscillator took the last time */
    const uint64_t unit = 16 * PER_MS;
    uint32_t entered = hal_millis(), start = ticks();
    if (!ms)
        return 0;
    uart_flush();
    if (pins_changed()) { /* while the core was awake */
        pins_forget(wake_pins);
        return hal_millis() - entered;
    }
    if (!started)
        rtc_start();
    started = true;
    uint32_t span = rtc_measure(), old = io_irq_off();
    uint64_t goal = ms * unit, gone = 16 * (uint64_t)(ticks() - start), before = gone;
    if (gone + waking >= goal || pins_changed()) {
        io_irq_restore(old);
        while (hal_millis() - entered < ms && !pins_changed())
            hal_sleep_ms(1);
        pins_forget(wake_pins);
        return hal_millis() - entered;
    }
    converters_off();
    uint32_t begun, first = time_now(&begun), last = rtc_now();
    io_change(PWR_CR, PWR_MODES, PWR_STOP);
    io_set(EXTI_RTSR, LINE_RTC);
    io_set(EXTI_EMR, LINE_RTC);
    io_set(SCB_SCR, SLEEPDEEP);
    while (gone + waking < goal && !pins_changed()) {
        uint64_t steps = (goal - gone - waking) / span + 1;
        rtc_sleep(steps < 4 * 0x10000 ? (uint32_t)steps : 4 * 0x10000);
        gone += rtc_since(&last) * span;
    }
    io_clear(SCB_SCR, SLEEPDEEP);
    io_clear(EXTI_EMR, LINE_RTC);
    io_clear(RTC_CR, WUTE | WUTIE);
    uint64_t woke = gone;
    start_clock();
    gone += rtc_since(&last) * span;
    waking = gone - woke;
    while (gone < goal && !pins_changed()) /* the oscillator was faster this time */
        gone += rtc_since(&last) * span;
    pins_forget(wake_pins);
    uint64_t passed = gone - before + 16 * begun + left;
    left = (uint32_t)(passed % unit);
    time_set(first + (uint32_t)(passed / unit));
    io_irq_restore(old);
    return hal_millis() - entered;
}

int hal_pin_wakes(hal_pin pin, bool on) {
    uint32_t line = pin & 15u, bit = BIT(line), port = pin >> 4, shift = line % 4 * 4;
    clocks_on(RCC_APB2ENR, BIT(14)); /* SYSCFG */
    bool same = (io_get(SYSCFG_EXTICR(line)) >> shift & 15) == port;
    if (on && (wake_pins & bit) && !same)
        return HAL_ERANGE;
    if (!on && !same)
        return HAL_OK;
    if (on)
        io_change(SYSCFG_EXTICR(line), 15u << shift, port << shift);
    /* As an interrupt that NVIC does not let through it leaves its flag, as an event it ends the sleep. */
    static const uint32_t registers[] = {EXTI_RTSR, EXTI_FTSR, EXTI_IMR, EXTI_EMR};
    for (uint32_t i = 0; i < COUNT(registers); i++)
        io_change(registers[i], bit, on ? bit : 0);
    wake_pins = on ? wake_pins | bit : wake_pins & ~bit;
    pins_forget(bit);
    return HAL_OK;
}
