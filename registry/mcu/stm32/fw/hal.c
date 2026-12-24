/* hal.c - hal.h for the STM32G4: clocks, time, pins, pulses, converters. RM is RM0440 Rev 8, DS the
 * datasheet of the STM32G431, DS12589 Rev 6. */
#include "stm32.h"

/* ------------------------------------------------------------------- core */

void irq_enable(int irq, uint32_t priority) {
    io_put8(NVIC_IPR(irq), priority << 4);
    io_put(NVIC_ICPR(irq), BIT(irq % 32));
    io_put(NVIC_ISER(irq), BIT(irq % 32));
}

/* ------------------------------------------------------------------- time */

/* SysTick counts down through the cycles of a millisecond, also while the core sleeps. */
#define TICK_ON 7u /* with its interrupt, from the clock of the core */
#define EXCEPTION_SYSTICK 15

static uint32_t milliseconds, reached; /* the latter in cycles of the millisecond that ran last */

/* Milliseconds, and the cycles of the one that runs. A millisecond is over when the counter is
 * behind where it was: it does not matter who looks first, SysTick_Handler() or somebody who
 * interrupts it. Somebody has to look in every millisecond. */
static uint32_t now(uint32_t *cycles) {
    uint32_t old = io_irq_off();
    *cycles = PER_MS - 1 - io_get(SYST_CVR);
    if (*cycles < reached)
        milliseconds++;
    reached = *cycles;
    uint32_t ms = milliseconds;
    io_irq_restore(old);
    return ms;
}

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

uint32_t ticks(void) {
    uint32_t cycles, ms = now(&cycles);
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
enum { PULL_NONE, PULL_UP, PULL_DOWN };

static void pin_set(hal_pin pin, uint32_t mode, bool open_drain, uint32_t pull, uint32_t slew) {
    two_bits(GPIO_OSPEEDR(pin), pin, slew);
    two_bits(GPIO_PUPDR(pin), pin, pull);
    io_change(GPIO_OTYPER(pin), MASK_OF(pin), open_drain ? MASK_OF(pin) : 0);
    two_bits(GPIO_MODER(pin), pin, mode);
}

void hal_pin_mode(hal_pin pin, hal_mode mode) {
    uint32_t pull = mode == HAL_IN_PULLUP ? PULL_UP : mode == HAL_IN_PULLDOWN ? PULL_DOWN : PULL_NONE;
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

void pin_function(hal_pin pin, uint32_t number, pin_drive drive, uint32_t slew) {
    uint32_t shift = 4 * (pin & 7u);
    uint32_t pull = drive == PUSH_PULL_UP || drive == OPEN_DRAIN_UP ? PULL_UP
                    : drive == INPUT_DOWN                           ? PULL_DOWN
                                                                    : PULL_NONE;
    uint32_t old = io_irq_off();
    io_change(GPIO_AFR(pin), 15u << shift, number << shift);
    pin_set(pin, MODE_FUNCTION, drive == OPEN_DRAIN || drive == OPEN_DRAIN_UP, pull, slew);
    io_irq_restore(old);
}

/* ----------------------------------------------------------------- timers */

/* Address, whether on APB2, bit of its clock and of its reset, by HAL_TIM1 .. */
static const struct {
    uint32_t base;
    uint8_t fast_bus, bit;
} timers[] = {
    [HAL_TIM1] = {0x40012c00, 1, 11},  [HAL_TIM8] = {0x40013400, 1, 13},  [HAL_TIM2] = {0x40000000, 0, 0},
    [HAL_TIM3] = {0x40000400, 0, 1},   [HAL_TIM4] = {0x40000800, 0, 2},   [HAL_TIM15] = {0x40014000, 1, 16},
    [HAL_TIM16] = {0x40014400, 1, 17}, [HAL_TIM17] = {0x40014800, 1, 18}, [HAL_TIM7] = {0x40001400, 0, 5},
};

uint32_t timer_on(uint8_t timer) {
    uint32_t enable = timers[timer].fast_bus ? RCC_APB2ENR : RCC_APB1ENR1;
    uint32_t old = io_irq_off();
    io_set(enable, BIT(timers[timer].bit));
    io_get(enable); /* RM 7.2.17: two cycles until it answers */
    io_irq_restore(old);
    return timers[timer].base;
}

uint32_t timer_fresh(uint8_t timer) {
    uint32_t reset = timers[timer].fast_bus ? RCC_APB2RSTR : RCC_APB1RSTR1;
    uint32_t old = io_irq_off();
    io_set(reset, BIT(timers[timer].bit));
    io_clear(reset, BIT(timers[timer].bit));
    io_irq_restore(old);
    return timer_on(timer);
}

#define PWM1_PRELOADED 0x68u

void hal_pwm_set(hal_pwm out, uint32_t hertz, uint32_t permille) {
    uint32_t tim = timer_on(out.timer), n = out.channel;
    uint32_t enable = BIT(4 * (n - 1) + (out.complementary ? 2 : 0)), shift = 8 * ((n - 1) & 1);
    bool runs = io_get(TIM_CR1(tim)) & TIM_CEN;

    /* A period that begins between two of these writes would have the wrong mixture. The timers of
     * this driver count upwards only and repeat nothing, so one that is left out is made up for by the next. */
    io_set(TIM_CR1(tim), TIM_ARPE | TIM_UDIS | TIM_URS);
    uint32_t steps = 0; /* high */
    if (hertz && permille) {
        uint32_t cycles = (HERTZ + hertz / 2) / hertz, divider = cycles / 65536;
        uint32_t period = (cycles + divider / 2) / (divider + 1);
        steps = permille >= 1000 ? period : (uint32_t)(((uint64_t)period * permille + 500) / 1000);
        io_put(TIM_PSC(tim), divider);
        io_put(TIM_ARR(tim), period - 1);
    }
    io_change(TIM_CCMR(tim, n), 0x100ffu << shift, PWM1_PRELOADED << shift);
    if (!(io_get(TIM_CCER(tim)) & enable)) { /* low at first, as nothing has been compared with yet */
        io_set(TIM_CCER(tim), enable);
        pin_function(out.pin, out.function, PUSH_PULL, 1);
    }
    if (!runs) { /* A first period without a pulse; then the first one is whole. */
        io_clear(TIM_CR1(tim), TIM_UDIS);
        io_put(TIM_EGR(tim), TIM_UG);
        if (timers[out.timer].fast_bus)
            io_set(TIM_BDTR(tim), TIM_MOE);
    }
    io_put(TIM_CCR(tim, n), steps);
    io_change(TIM_CR1(tim), TIM_UDIS, TIM_CEN);
}

/* ------------------------------------------------------------- converters */

/* DS table 12: channels of ADC1 and ADC2. The STM32G474 has the same ones on these pins. */
static const struct {
    hal_pin pin;
    uint8_t channel[2];
} inputs[] = {
    {HAL_PA0, {1, 1}},  {HAL_PA1, {2, 2}},    {HAL_PA2, {3, 0}},   {HAL_PA3, {4, 0}},  {HAL_PA4, {0, 17}},
    {HAL_PA5, {0, 13}}, {HAL_PA6, {0, 3}},    {HAL_PA7, {0, 4}},   {HAL_PB0, {15, 0}}, {HAL_PB1, {12, 0}},
    {HAL_PB2, {0, 12}}, {HAL_PB11, {14, 14}}, {HAL_PB12, {11, 0}}, {HAL_PB14, {5, 0}}, {HAL_PB15, {0, 15}},
    {HAL_PC0, {6, 6}},  {HAL_PC1, {7, 7}},    {HAL_PC2, {8, 8}},   {HAL_PC3, {9, 9}},  {HAL_PC4, {0, 5}},
    {HAL_PC5, {0, 11}}, {HAL_PF0, {10, 0}},   {HAL_PF1, {0, 10}},
};

uint32_t adc_channel(uint32_t adc, hal_pin pin) {
    for (uint32_t i = 0; i < sizeof inputs / sizeof inputs[0]; i++)
        if (inputs[i].pin == pin)
            return inputs[i].channel[adc == ADC2];
    return 0;
}

#define ADCAL BIT(31)
#define ADVREGEN BIT(28)
#define VREFEN BIT(22)
#define VREFINT 18

void adc_sampling(uint32_t adc, uint32_t channel, uint32_t code) {
    uint32_t shift = 3 * (channel % 10);
    io_change(ADC_SMPR(adc, channel), 7u << shift, code << shift);
}

/* RM 21.4.6 to 21.4.9 */
void adc_on(void) {
    static const uint32_t both[2] = {ADC1, ADC2};
    if (io_get(RCC_AHB2ENR) & BIT(13))
        return;
    io_set(RCC_AHB2ENR, BIT(13));
    io_get(RCC_AHB2ENR);
    io_put(ADC12_CCR, 3u << 16 | VREFEN); /* a quarter of the clock of the bus */
    for (int i = 0; i < 2; i++) {
        io_put(ADC_CR(both[i]), 0); /* out of DEEPPWD */
        io_put(ADC_CR(both[i]), ADVREGEN);
    }
    hal_delay_us(21); /* DS table 66: 20 us */
    for (int i = 0; i < 2; i++) {
        uint32_t adc = both[i];
        io_put(ADC_CR(adc), ADVREGEN | ADCAL);
        if (!turns(ADC_CR(adc), ADCAL, 0, 1000))
            io_give_up();
        hal_delay_us(1); /* RM 21.4.8: 4 cycles of the converter between ADCAL and ADEN */
        io_put(ADC_ISR(adc), ADRDY);
        io_put(ADC_CR(adc), ADVREGEN | ADEN);
        if (!turns(ADC_ISR(adc), ADRDY, ADRDY, 1000))
            io_give_up();
        for (uint32_t channel = 1; channel <= 18; channel++)
            adc_sampling(adc, channel, SAMPLE_47_5);
    }
    adc_sampling(ADC1, VREFINT, SAMPLE_247_5); /* DS table 24 wants 4 us, this is 5.8 */
}

/* One conversion, 0..4095. Those in step with a motor may come in between. */
static uint32_t convert(uint32_t adc, uint32_t channel) {
    io_put(ADC_SQR1(adc), channel << 6);
    io_put(ADC_ISR(adc), EOC);
    io_put(ADC_CR(adc), ADVREGEN | ADSTART); /* the other bits do nothing when written 0 */
    if (!turns(ADC_ISR(adc), EOC, EOC, 10000))
        io_give_up();
    return io_get(ADC_DR(adc));
}

uint16_t hal_adc_read(hal_adc in) {
    uint32_t adc = adc_channel(ADC1, in.pin) ? ADC1 : ADC2;
    adc_on();
    hal_pin_mode(in.pin, HAL_ANALOG);
    return (uint16_t)(convert(adc, adc_channel(adc, in.pin)) * 65535 / 4095);
}

/* The maker measured the reference at 3.0 V, DS table 24. */
#define VREFINT_CAL 0x1fff75aau

uint32_t hal_supply_mv(void) {
    adc_on();
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++)
        sum += convert(ADC1, VREFINT);
    return (3000 * 16 * io_get16(VREFINT_CAL) + sum / 2) / sum;
}

/* ------------------------------------------------------------------ start */

static hal_reset_cause reset_cause;

/* RM 7.4.30. Every reset pulls NRST, so its flag alone means that somebody else did. */
static hal_reset_cause find_cause(void) {
    uint32_t flags = io_get(RCC_CSR);
    io_put(RCC_CSR, BIT(23)); /* the next one shall not find them */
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

#define HPRE_2 (8u << 4)
#define SW_PLL 3u
#define SWS 0xcu

/* 16 MHz / 4 * 85 / 2, for which RM 6.1.5 prescribes the boost of range 1, four wait states and a
 * microsecond at half the speed in between. */
static void start_clock(void) {
    io_put(PWR_CR5, 0); /* R1MODE */
    io_put(FLASH_ACR, 0x700 | 4);
    if (!turns(PWR_SR2, BIT(10), 0, 1000) || !turns(FLASH_ACR, 15, 4, 1000))
        io_give_up();
    io_put(RCC_PLLCFGR, 2 | 3u << 4 | 85u << 8 | BIT(24));
    io_set(RCC_CR, BIT(24));
    if (!turns(RCC_CR, BIT(25), BIT(25), 1000))
        io_give_up();
    io_put(RCC_CFGR, HPRE_2 | SW_PLL);
    if (!turns(RCC_CFGR, SWS, SW_PLL << 2, 1000))
        io_give_up();
    hal_delay_us(1); /* two, as the core still runs at half its speed */
    io_put(RCC_CFGR, SW_PLL);
}

void hal_init(void) {
    io_put(SCB_CPACR, 0xf00000); /* floating point */
    io_set(DEMCR, BIT(24));      /* the counter of hal_cycles() */
    io_put(DWT_CYCCNT, 0);
    io_put(DWT_CTRL, 1);
    io_set(RCC_AHB2ENR, 0x7f); /* all ports */
    io_set(RCC_APB2ENR, BIT(0));
    io_set(RCC_APB1ENR1, BIT(28));
    io_get(RCC_APB1ENR1);
    reset_cause = find_cause();
    io_set(PWR_CR3, BIT(14)); /* RM 6.4.3: no pull-downs of USB-C at PB4 and PB6 */
    start_clock();
    io_put8(SCB_SHPR(EXCEPTION_SYSTICK), PRIORITY_TIME << 4);
    io_put(SYST_RVR, PER_MS - 1);
    io_put(SYST_CVR, 0);
    milliseconds = reached = 0;
    io_put(SYST_CSR, TICK_ON);
}
