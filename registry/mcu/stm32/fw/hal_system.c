/* hal_system.c - clocks, time, sleep, pins, and why the chip has started, for the STM32G4. */
#include "board.h"
#include "stm32.h"

/* ------------------------------------------------------------------- clock */

/* The PLL makes 340 MHz, and half of it is SYSCLK. Its input behind the divider is 4 or 5 MHz, for the
 * rate has to be a whole multiple. */
#ifdef BOARD_CHIP_HSE_HERTZ
#define PLL_SOURCE 3u
#define PLL_IN BOARD_CHIP_HSE_HERTZ
#else
#define PLL_SOURCE 2u
#define PLL_IN 16000000
#endif
#define PLL_STEP (PLL_IN % 4000000 == 0 ? 4000000 : 5000000)
_Static_assert(PLL_IN % PLL_STEP == 0 && PLL_IN / PLL_STEP <= 16 && PLL_IN >= 4000000 && PLL_IN <= 48000000,
               "the crystal has to be a multiple of 4 or 5 MHz up to 48 MHz");

static void clock_start(void) {
    /* RM 6.1.5: above 150 MHz the regulator needs its boost mode; for a microsecond after the switch the
     * core has to run at half the frequency. */
    RCC_APB1ENR1 |= BIT(28); /* PWR */
    (void)RCC_APB1ENR1;
    PWR_CR3 |= BIT(14); /* UCPD1_DBDIS: PB4 and PB6 would pull down for a USB-C source (RM 6.4.3) */
    PWR_CR5 = 0;
    while (PWR_SR2 & BIT(10)) {
    }
    FLASH_ACR = BIT(8) | BIT(9) | BIT(10) | 4; /* prefetch, both caches; RM table 9 */
    while ((FLASH_ACR & 15) != 4) {
    }
#ifdef BOARD_CHIP_HSE_HERTZ
    RCC_CR |= HSEON; /* a crystal that does not start leaves nothing to go on with: the watchdog of the board */
    while (!(RCC_CR & HSERDY)) {
    }
#endif
    RCC_PLLCFGR = PLL_SOURCE | (PLL_IN / PLL_STEP - 1) << 4 | (2 * HERTZ / PLL_STEP) << 8 | PLLREN;
    RCC_CR |= PLLON;
    while (!(RCC_CR & PLLRDY)) {
    }
    RCC_CFGR = HPRE_2 | SW_PLL;
    while ((RCC_CFGR & SWS) != SW_PLL << 2) {
    }
    wait_cycles(cycles(), PER_US);
    RCC_CFGR = SW_PLL;
}

/* ------------------------------------------------------------------- start */

static hal_reset_cause reset_cause;

hal_reset_cause hal_reset_reason(void) {
    return reset_cause;
}

/* RM 7.4.28. The flags add up until they are cleared here. The chip pulls its reset pin low at every
 * reset (RM 7.1.2), so that flag comes with all others. */
static hal_reset_cause find_cause(void) {
    uint32_t flags = RCC_CSR;
    RCC_CSR = flags | BIT(23); /* RMVF */
    if (flags & BIT(27))
        return HAL_RESET_POWER;
    if (flags & (BIT(29) | BIT(30)))
        return HAL_RESET_WATCHDOG;
    return flags & BIT(28) ? HAL_RESET_SOFTWARE : HAL_RESET_PIN;
}

void hal_init(void) {
    reset_cause = find_cause();
    DEMCR |= TRCENA;
    DWT_CYCCNT = 0;
    DWT_CTRL |= 1;
    clock_start();
    RCC_AHB2ENR |= 0x7f;   /* all ports */
    RCC_APB2ENR |= BIT(0); /* SYSCFG */
    STK_LOAD = PER_MS - 1;
    STK_VAL = 0;
    SCB_SHPR(15) = FIRST_TIME << 4;
    STK_CTRL = 7;
}

/* -------------------------------------------------------------------- time */

static volatile uint32_t millis;

void SysTick_Handler(void);
void SysTick_Handler(void) {
    millis++;
}

uint32_t hal_millis(void) {
    return millis;
}

/* Milliseconds, and cycles in the present one. The counter may have turned round while its interrupt
 * still waits, because this one has no lower priority or has switched them off. */
static uint32_t now(uint32_t *in_ms) {
    uint32_t mask = irqs_off();
    uint32_t left = STK_VAL, ms = millis;
    if (SCB_ICSR & PENDSTSET) {
        left = STK_VAL;
        ms++;
    }
    irqs_back(mask);
    *in_ms = PER_MS - 1 - left;
    return ms;
}

uint32_t hal_micros(void) {
    uint32_t in_ms, ms = now(&in_ms);
    return ms * 1000 + in_ms / PER_US;
}

void hal_delay_us(uint32_t us) {
    uint32_t since = cycles();
    for (; us > 1000; us -= 1000, since += PER_MS)
        wait_cycles(since, PER_MS);
    wait_cycles(since, us * PER_US);
}

void hal_idle(void) {
    __asm__ volatile("wfi" : : : "memory");
}

void hal_sleep_ms(uint32_t ms) {
    for (uint32_t start = millis; millis - start <= ms;)
        hal_idle();
}

/* -------------------------------------------------------------------- pins */

static void field(volatile uint32_t *reg, uint32_t mask, uint32_t shift, uint32_t value) {
    uint32_t irqs = irqs_off(); /* an interrupt may set up another pin of this port */
    *reg = (*reg & ~(mask << shift)) | value << shift;
    irqs_back(irqs);
}

enum { MODE_IN, MODE_OUT, MODE_SIGNAL, MODE_ANALOG };

static void configure(hal_pin pin, uint32_t mode, uint32_t open, uint32_t speed, uint32_t pull) {
    gpio *port = PORT(pin);
    uint32_t n = pin & 15;
    field(&port->otyper, 1, n, open);
    field(&port->ospeedr, 3, 2 * n, speed);
    field(&port->pupdr, 3, 2 * n, pull);
    field(&port->moder, 3, 2 * n, mode);
}

void hal_pin_mode(hal_pin pin, hal_mode mode) {
    static const struct {
        uint8_t mode, open, pull;
    } as[] = {
        [HAL_IN] = {MODE_IN, 0, NO_PULL},
        [HAL_IN_PULLUP] = {MODE_IN, 0, PULL_UP},
        [HAL_IN_PULLDOWN] = {MODE_IN, 0, PULL_DOWN},
        [HAL_OUT] = {MODE_OUT, 0, NO_PULL},
        [HAL_OUT_OPEN_DRAIN] = {MODE_OUT, 1, NO_PULL},
        [HAL_ANALOG] = {MODE_ANALOG, 0, NO_PULL},
    };
    configure(pin, as[mode].mode, as[mode].open, 0, as[mode].pull);
}

void pin_signal(hal_signal to, int output, int pull) {
    if (to.pin == HAL_NO_PIN)
        return;
    uint32_t n = to.pin & 15;
    field(&PORT(to.pin)->afr[n >> 3], 15, 4 * (n & 7), to.function);
    /* Speed 2 follows 50 MHz at 50 pF and 100 MHz at 10 pF (DS12589 table 55). */
    configure(to.pin, MODE_SIGNAL, (uint32_t)output, 2, (uint32_t)pull);
}

void hal_pin_write(hal_pin pin, bool high) {
    PORT(pin)->bsrr = BIT((pin & 15) + (high ? 0 : 16));
}

bool hal_pin_read(hal_pin pin) {
    return PORT(pin)->idr >> (pin & 15) & 1;
}
