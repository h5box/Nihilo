/* hal.c - clocks, time, interrupts, pins, resets and watchdogs of the ESP32-C3.
 *
 * After the ESP32-C3 Technical Reference Manual, V1.4 (TRM). */
#include "hal.h"
#include "hal_sleep.h"
#include "irq.h"

/* ------------------------------------------------------------- interrupts */

static void (*handlers[IRQ_COUNT])(void);

/* TRM 1.5.3.1: lets the more urgent ones in while the handler runs. */
static void give_way(void (*handler)(void)) {
    uint32_t mepc, mstatus;
    __asm__ volatile("csrr %0, mepc\n csrr %1, mstatus" : "=&r"(mepc), "=r"(mstatus));
    CPU_INT_THRESH = PRIORITY;
    __asm__ volatile("fence\n csrsi mstatus, 8" : : : "memory");
    handler();
    __asm__ volatile("csrci mstatus, 8" : : : "memory");
    CPU_INT_THRESH = 0;
    __asm__ volatile("fence\n csrw mepc, %0\n csrw mstatus, %1" : : "r"(mepc), "r"(mstatus) : "memory");
}

/* Exceptions, and interrupts nobody has a handler for: the device starts anew instead of hanging
 * until somebody pulls the plug. hal_reset_reason() is HAL_RESET_SOFTWARE then. */
__attribute__((interrupt, used, aligned(4))) void hal_trap(void) {
    uint32_t cause;
    __asm__ volatile("csrr %0, mcause" : "=r"(cause));
    uint32_t irq = cause & 0x7fffffff;
    if (cause >> 31 && irq < IRQ_COUNT && handlers[irq]) {
        if (irq == IRQ_TICK)
            give_way(handlers[irq]);
        else
            handlers[irq]();
        return;
    }
    RTC_OPTIONS0 = RTC_OPTIONS0 | SW_SYS_RST;
    for (;;) {
    }
}

/* TRM 1.5.3.2 */
void hal_irq(int irq, int source, void (*handler)(void)) {
    uint32_t before = hal_irq_off();
    handlers[irq] = handler;
    INTERRUPT_MAP(source) = (uint32_t)irq;
    CPU_INT_TYPE &= ~BIT(irq);
    CPU_INT_PRI(irq) = irq == IRQ_TICK ? TICK_PRIORITY : PRIORITY;
    CPU_INT_ENABLE |= BIT(irq);
    __asm__ volatile("fence");
    hal_irq_on(before);
}

void hal_analog_set(uint32_t block, uint32_t which, uint32_t mask, uint32_t value) {
    /* The program in the ROM opens a block by its bit, and all others are shut. */
    uint32_t shut = ANA_CONFIG, bit = block == ANA_PLL ? BIT(17) : block == ANA_SAR ? BIT(18) : BIT(14);
    ANA_CONFIG2 &= ~ANA_CONFIG2_HOST;
    ANA_CONFIG = ~bit;
    ANA_BUS = ANA_GO | which << 8 | block;
    while (ANA_BUS & ANA_BUSY) {
    }
    value |= (ANA_BUS >> 16 & 0xff) & ~mask;
    ANA_BUS = ANA_GO | ANA_WRITE | value << 16 | which << 8 | block;
    while (ANA_BUS & ANA_BUSY) {
    }
    if (block != ANA_SAR)
        ANA_CONFIG = shut;
}

void hal_unit_on(uint32_t bits) {
    uint32_t before = hal_irq_off();
    SYSTEM_PERIP_CLK_EN0 |= bits;
    SYSTEM_PERIP_RST_EN0 |= bits;
    SYSTEM_PERIP_RST_EN0 &= ~bits;
    hal_irq_on(before);
}

/* ------------------------------------------------------------------- time */

/* TRM 10.5.1. An interrupt may ask in between, so the lower half is read twice. */
static uint64_t ticks(void) {
    SYSTIMER_UNIT0_OP = UPDATE;
    while (!(SYSTIMER_UNIT0_OP & VALUE_VALID)) {
    }
    uint32_t low, high, again = SYSTIMER_UNIT0_VALUE_LO;
    do {
        low = again;
        high = SYSTIMER_UNIT0_VALUE_HI;
        again = SYSTIMER_UNIT0_VALUE_LO;
    } while (again != low);
    return (uint64_t)high << 32 | low;
}

uint64_t hal_ticks(void) {
    return ticks();
}

/* The beat of hal_every() begins a new period: what one does over which the count has jumped no document says. */
void hal_ticks_set(uint64_t count) {
    bool beats = SYSTIMER_CONF & TARGET_WORK_EN(BEAT);
    SYSTIMER_CONF &= ~TARGET_WORK_EN(BEAT);
    SYSTIMER_UNIT0_LOAD_HI = (uint32_t)(count >> 32);
    SYSTIMER_UNIT0_LOAD_LO = (uint32_t)count;
    SYSTIMER_UNIT0_LOAD = 1;
    if (!beats)
        return;
    SYSTIMER_TARGET_CONF(BEAT) &= ~PERIOD_MODE;
    SYSTIMER_COMP_LOAD(BEAT) = 1;
    SYSTIMER_TARGET_CONF(BEAT) |= PERIOD_MODE;
    SYSTIMER_CONF |= TARGET_WORK_EN(BEAT);
}

/* A target that has gone by raises the alarm at once, TRM table 10.4-2. */
static void set_target(int n, uint64_t when) {
    uint32_t before = hal_irq_off(); /* the register belongs to the beat of hal_timer.h as well */
    SYSTIMER_CONF &= ~TARGET_WORK_EN(n);
    SYSTIMER_TARGET_HI(n) = (uint32_t)(when >> 32);
    SYSTIMER_TARGET_LO(n) = (uint32_t)when;
    SYSTIMER_COMP_LOAD(n) = 1;
    SYSTIMER_INT_CLR = BIT(n);
    SYSTIMER_CONF |= TARGET_WORK_EN(n);
    hal_irq_on(before);
}

static volatile bool waiting;

/* If the alarm comes after the core has looked at the time and before it sleeps, nothing would
 * wake it any more. So there is always another one. */
static void on_alarm(void) {
    SYSTIMER_CONF &= ~TARGET_WORK_EN(ALARM);
    SYSTIMER_INT_CLR = BIT(ALARM);
    if (waiting)
        set_target(ALARM, ticks() + TICKS_PER_MS);
}

static void sleep_until(uint64_t when) {
    uint32_t before = hal_irq_off();
    set_target(ALARM, when);
    waiting = true;
    hal_irq_on(before);
}

static void slept(void) {
    waiting = false;
}

/* What hal_millis() says at the start. `nihilo sim --wrap` begins shortly before the count is full, which takes 49 days
 * otherwise. */
#ifndef HAL_BEGINS_MS
#define HAL_BEGINS_MS 0u
#endif

uint32_t hal_micros(void) {
    return (uint32_t)(ticks() / 16) + HAL_BEGINS_MS * 1000u;
}

/* ticks() / 16000 without a division of 64 bits: 2^32 is 34359738 * 125 + 46. */
uint32_t hal_millis(void) {
    uint64_t eighths = ticks() >> 7;
    uint32_t high = (uint32_t)(eighths >> 32), low = (uint32_t)eighths;
    return high * 34359738 + low / 125 + (low % 125 + high * 46) / 125 + HAL_BEGINS_MS;
}

void hal_delay_us(uint32_t us) {
    uint64_t end = ticks() + (uint64_t)us * 16 + 1;
    while (ticks() < end) {
        /* An interrupt that waits as well takes the target away, so the time decides. */
        set_target(DELAY, end);
        while (!(SYSTIMER_INT_RAW & BIT(DELAY))) {
        }
    }
}

void hal_sleep_ms(uint32_t ms) {
    uint64_t end = ticks() + (uint64_t)ms * TICKS_PER_MS + 1;
    while (ticks() < end) {
        sleep_until(end);
        __asm__ volatile("wfi");
    }
    slept();
}

void hal_idle(void) {
    sleep_until(ticks() + TICKS_PER_MS);
    __asm__ volatile("wfi");
    slept();
}

/* ------------------------------------------------------------------- pins */

void hal_pin_mode(hal_pin pin, hal_mode mode) {
    if (pin >= PINS)
        return;
    uint32_t mux = MCU_SEL_GPIO | FUN_DRV_DEFAULT;
    if (mode != HAL_ANALOG)
        mux |= FUN_IE;
    if (mode == HAL_IN_PULLUP)
        mux |= FUN_WPU;
    if (mode == HAL_IN_PULLDOWN)
        mux |= FUN_WPD;
    bool out = mode == HAL_OUT || mode == HAL_OUT_OPEN_DRAIN;
    if (pin == HAL_IO18 || pin == HAL_IO19)
        USB_CONF0 = (USB_CONF0 | PAD_PULL_OVERRIDE) & ~(DP_PULLUP | USB_PAD_ENABLE);
    if (!out)
        GPIO_ENABLE_W1TC = BIT(pin);
    /* An interrupt stays with its pin. */
    uint32_t rest = GPIO_PIN(pin) & (INT_TYPE_MASK | INT_ENA);
    GPIO_PIN(pin) = rest | (mode == HAL_OUT_OPEN_DRAIN ? PAD_DRIVER_OPEN : 0);
    GPIO_FUNC_OUT_SEL(pin) = SIGNAL_GPIO_OUT | OEN_SEL;
    IO_MUX_GPIO(pin) = mux;
    if (out)
        GPIO_ENABLE_W1TS = BIT(pin);
}

void hal_pin_write(hal_pin pin, bool high) {
    if (high)
        GPIO_OUT_W1TS = BIT(pin);
    else
        GPIO_OUT_W1TC = BIT(pin);
}

bool hal_pin_read(hal_pin pin) {
    return GPIO_IN >> pin & 1;
}

static void (*watchers[PINS])(void);
static uint8_t edges[PINS]; /* that they are called for, as hal_edge */
uint32_t hal_wake_pins;
static uint32_t heard;      /* pins that a peripheral listens to */
static uint32_t inputs_off; /* for as long as the chip sleeps */
volatile uint32_t hal_wake_changed;

/* A pin that ends a sleep tells of both edges, and its watcher may want only one. */
static void tell(uint32_t changed, uint32_t level) {
    hal_wake_changed |= changed & hal_wake_pins;
    for (int pin = 0; pin < PINS; pin++) {
        hal_edge edge = level >> pin & 1 ? HAL_EDGE_RISING : HAL_EDGE_FALLING;
        bool wanted = !(hal_wake_pins >> pin & 1) || (edges[pin] & edge);
        if (changed >> pin & 1 && watchers[pin] && wanted)
            watchers[pin]();
    }
}

/* Cleared first: a change during a handler calls it once more. */
static void on_gpio(void) {
    uint32_t changed = GPIO_STATUS;
    GPIO_STATUS_W1TC = changed;
    tell(changed, GPIO_IN);
}

static void look_at(hal_pin pin) {
    uint32_t edge = hal_wake_pins >> pin & 1 ? HAL_EDGE_BOTH : edges[pin];
    uint32_t conf = GPIO_PIN(pin) & ~(INT_TYPE_MASK | INT_ENA);
    GPIO_PIN(pin) = conf;
    GPIO_STATUS_W1TC = BIT(pin);
    if (!edge)
        return;
    hal_irq(IRQ_GPIO, SOURCE_GPIO, on_gpio);
    GPIO_PIN(pin) = conf | edge << INT_TYPE_SHIFT | INT_ENA;
}

void hal_pin_watch(hal_pin pin, hal_edge edge, void (*handler)(void)) {
    if (pin >= PINS)
        return;
    uint32_t before = hal_irq_off();
    watchers[pin] = handler;
    edges[pin] = handler ? edge : HAL_EDGE_NONE;
    look_at(pin);
    hal_irq_on(before);
}

int hal_pin_wakes(hal_pin pin, bool on) {
    if (pin >= PINS)
        return HAL_ERANGE;
    uint32_t before = hal_irq_off();
    hal_wake_pins = (hal_wake_pins & ~BIT(pin)) | (uint32_t)on << pin;
    hal_wake_changed &= ~BIT(pin);
    look_at(pin);
    hal_irq_on(before);
    return 0;
}

/* An input that hangs between the levels takes 90 uA, measured, which is more than the rest of the chip. So all are
 * switched off that nobody waits for, but those with a level of their own. Those of the flash are not ours. */
static bool hangs(int pin) {
    if ((pin > 10 && pin < 18) || (hal_wake_pins | heard) >> pin & 1 || GPIO_ENABLE >> pin & 1)
        return false;
    return (IO_MUX_GPIO(pin) & (FUN_IE | FUN_WPU | FUN_WPD)) == FUN_IE && !(GPIO_PIN(pin) & INT_TYPE_MASK);
}

/* While the clocks stand still no edge is seen, only a level. So each pin waits for the one that it does not have,
 * TRM register 5.13. True: one has changed already. */
bool hal_pins_doze(uint32_t *kept) {
    uint32_t level = GPIO_IN;
    if (GPIO_STATUS & hal_wake_pins)
        return true;
    inputs_off = 0;
    for (int pin = 0; pin < PINS; pin++)
        if (hangs(pin)) {
            inputs_off |= BIT(pin);
            IO_MUX_GPIO(pin) &= ~FUN_IE;
        }
    for (int pin = 0; pin < PINS; pin++) {
        if (!(hal_wake_pins >> pin & 1))
            continue;
        kept[pin] = GPIO_PIN(pin);
        GPIO_PIN(pin) = (kept[pin] & ~(INT_TYPE_MASK | INT_ENA)) |
                        (level >> pin & 1 ? INT_TYPE_LOW : INT_TYPE_HIGH) << INT_TYPE_SHIFT | WAKEUP_ENABLE;
    }
    return false;
}

void hal_pins_woke(const uint32_t *kept) {
    /* The bit comes with the level that was waited for, and stays when that is over. */
    uint32_t changed = GPIO_STATUS & hal_wake_pins, level = GPIO_IN;
    for (int pin = 0; pin < PINS; pin++) {
        if (hal_wake_pins >> pin & 1)
            GPIO_PIN(pin) = kept[pin];
        if (inputs_off >> pin & 1)
            IO_MUX_GPIO(pin) |= FUN_IE;
    }
    GPIO_STATUS_W1TC = changed;
    tell(changed, level);
}

void hal_pin_output(int pin, int signal) {
    GPIO_FUNC_OUT_SEL(pin) = (uint32_t)signal | OEN_SEL;
    IO_MUX_GPIO(pin) = (IO_MUX_GPIO(pin) & ~MCU_SEL_MASK) | MCU_SEL_GPIO;
    GPIO_ENABLE_W1TS = BIT(pin);
}

void hal_pin_input(int pin, int signal) {
    heard |= BIT(pin);
    IO_MUX_GPIO(pin) = (IO_MUX_GPIO(pin) & ~MCU_SEL_MASK) | MCU_SEL_GPIO | FUN_IE;
    GPIO_FUNC_IN_SEL(signal) = (uint32_t)pin | SIG_IN_SEL;
}

/* ------------------------------------------------- start, resets, watchdogs */

/* TRM 12.2.2.4: the watchdogs of the RTC and of timer group 0 run after a start from the flash. */
static void stop_watchdogs(void) {
    TIMG_WDTWPROTECT(0) = WDT_KEY;
    TIMG_WDTCONFIG0(0) = WDT_CONF_UPDATE_EN;
    TIMG_WDTWPROTECT(0) = 0;
    RTC_WDTWPROTECT = WDT_KEY;
    RTC_WDTCONFIG0 = 0;
    RTC_WDTWPROTECT = 0;
    /* TRM 12.3.2.2: this one cannot be stopped, but feeds itself. */
    RTC_SWD_WPROTECT = SWD_KEY;
    RTC_SWD_CONF |= SWD_AUTO_FEED_EN;
    RTC_SWD_WPROTECT = 0;
}

void hal_init(void) {
    stop_watchdogs();
    /* TRM table 6.2-2: 480 MHz / 6. The PLL runs already, the ROM needs it for the USB port. */
    SYSTEM_CPU_PER_CONF = (SYSTEM_CPU_PER_CONF & ~3u) | PLL_FREQ_SEL_480M;
    SYSTEM_SYSCLK_CONF = SOC_CLK_SEL_PLL;
    /* mpcer, mpcmr: count cycles, always */
    __asm__ volatile("csrwi 0x7e0, 1\n csrwi 0x7e1, 1");
    CPU_INT_ENABLE = 0;
    CPU_INT_THRESH = 0;
    hal_unit_on(PERIP_SYSTIMER);
    SYSTIMER_INT_ENA = BIT(ALARM);
    hal_irq(IRQ_ALARM, SOURCE_SYSTIMER0, on_alarm);
    __asm__ volatile("csrsi mstatus, 8");
}

/* TRM table 6.1-1 */
hal_reset_cause hal_reset_reason(void) {
    switch (RTC_RESET_STATE & 63) {
    case 0x03: /* software: the whole system */
    case 0x0c: /* software: the core alone */
        return HAL_RESET_SOFTWARE;
    case 0x07:
    case 0x08:
    case 0x09:
    case 0x0b:
    case 0x0d:
    case 0x10:
    case 0x11:
    case 0x12:
        return HAL_RESET_WATCHDOG;
    case 0x15: /* from the USB port */
    case 0x16:
        return HAL_RESET_PIN;
    default:
        return HAL_RESET_POWER;
    }
}

/* Periods of the crystal in 256 of the slow oscillator, TRM 11.2.5 */
uint32_t hal_slow_periods(void) {
    TIMG_RTCCALICFG = 256u << RTC_CALI_MAX_SHIFT;
    TIMG_RTCCALICFG = 256u << RTC_CALI_MAX_SHIFT | RTC_CALI_START;
    while (!(TIMG_RTCCALICFG & RTC_CALI_RDY)) {
    }
    return TIMG_RTCCALICFG1 >> 7;
}

/* That of timer group 0 keeps the time: a reset over the USB port clears it, so that a computer can load a new program.
 * The one of the RTC does not know that reset. On a real chip it threw the loader out after half a second, each
 * time that a program was to be loaded. It has its own oscillator, though, and nothing that a program does to the
 * clocks stops it, so it stands behind the first with a time in which a computer has long taken it away. */
#define BEHIND_MS 8000u

void hal_watchdog_start(uint32_t ms) {
    /* 256 * 40 MHz / 1000 = 10240000. Of the first stage the hardware takes twice the number, TRM 12.2.2.2. */
    uint64_t behind = ms < BEHIND_MS / 2 ? BEHIND_MS : 2 * (uint64_t)ms;
    uint64_t periods = behind * 10240000 / hal_slow_periods() / 2;
    uint32_t before = hal_irq_off();
    RTC_WDTWPROTECT = WDT_KEY;
    RTC_WDTCONFIG0 = 0;
    RTC_WDTCONFIG1 = periods < UINT32_MAX ? (uint32_t)periods : UINT32_MAX;
    RTC_WDTFEED = BIT(31);
    RTC_WDTCONFIG0 = RTC_WDT_EN | WDT_STG0_RESET_ALL | WDT_RESET_LENGTHS;
    RTC_WDTWPROTECT = 0;
    TIMG_WDTWPROTECT(0) = WDT_KEY;
    TIMG_WDTCONFIG0(0) = WDT_CONF_UPDATE_EN;
    TIMG_WDTCONFIG1(0) = 40000u << 16; /* periods of the crystal in a millisecond */
    TIMG_WDTCONFIG2(0) = ms < UINT32_MAX ? ms + 1 : ms;
    TIMG_WDTFEED(0) = 1;
    TIMG_WDTCONFIG0(0) = TIMG_WDT_EN | TIMG_WDT_STG0_RESET | WDT_USE_XTAL | TIMG_WDT_RESET_LENGTHS | WDT_CONF_UPDATE_EN;
    TIMG_WDTWPROTECT(0) = 0;
    hal_irq_on(before);
}

void hal_watchdog_feed(void) {
    uint32_t before = hal_irq_off();
    TIMG_WDTWPROTECT(0) = WDT_KEY;
    TIMG_WDTFEED(0) = 1;
    TIMG_WDTWPROTECT(0) = 0;
    RTC_WDTWPROTECT = WDT_KEY;
    RTC_WDTFEED = BIT(31);
    RTC_WDTWPROTECT = 0;
    hal_irq_on(before);
}
