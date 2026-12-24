/* hal_pwm.c - hal_pwm_set() for the STM32F4, and the clocks of its timers for all who use one. RM is RM0090
 * Rev 23. */
#include "stm32.h"

/* Address, whether on APB2 and with a break input, bit of its clock and of its reset, by HAL_TIM1 .. */
static const struct {
    uint32_t base;
    uint8_t fast_bus, breaks, bit;
} timers[] = {
    [HAL_TIM1] = {0x40010000, 1, 1, 0},   [HAL_TIM2] = {0x40000000, 0, 0, 0},  [HAL_TIM3] = {0x40000400, 0, 0, 1},
    [HAL_TIM4] = {0x40000800, 0, 0, 2},   [HAL_TIM5] = {0x40000c00, 0, 0, 3},  [HAL_TIM7] = {0x40001400, 0, 0, 5},
    [HAL_TIM8] = {0x40010400, 1, 1, 1},   [HAL_TIM9] = {0x40014000, 1, 0, 16}, [HAL_TIM10] = {0x40014400, 1, 0, 17},
    [HAL_TIM11] = {0x40014800, 1, 0, 18}, [HAL_TIM12] = {0x40001800, 0, 0, 6}, [HAL_TIM13] = {0x40001c00, 0, 0, 7},
    [HAL_TIM14] = {0x40002000, 0, 0, 8},
};

uint32_t timer_on(uint8_t timer) {
    uint32_t enable = timers[timer].fast_bus ? RCC_APB2ENR : RCC_APB1ENR;
    uint32_t old = io_irq_off();
    io_set(enable, BIT(timers[timer].bit));
    io_get(enable); /* RM 7.2.12: some cycles until it answers */
    io_irq_restore(old);
    return timers[timer].base;
}

uint32_t timer_fresh(uint8_t timer) {
    uint32_t reset = timers[timer].fast_bus ? RCC_APB2RSTR : RCC_APB1RSTR;
    uint32_t old = io_irq_off();
    io_set(reset, BIT(timers[timer].bit));
    io_clear(reset, BIT(timers[timer].bit));
    io_irq_restore(old);
    return timer_on(timer);
}

/* RM 7.2: a timer runs twice as fast as its bus. */
uint32_t timer_hertz(uint8_t timer) {
    return 2 * (timers[timer].fast_bus ? APB2_HERTZ : APB1_HERTZ);
}

void timer_drives(uint8_t timer) {
    if (timers[timer].breaks)
        io_set(TIM_BDTR(timers[timer].base), TIM_MOE);
}

/* The timer has a new period: outputs of its that were set before keep their share of it. */
static void keep_duties(uint32_t tim, uint64_t old, uint64_t period) {
    uint32_t on = io_get(TIM_CCER(tim));
    for (uint32_t i = 0; i < 4 && old != period; i++)
        if (on >> 4 * i & 5) /* CCxE and CCxNE */
            io_put(TIM_CCR(tim, i + 1), (uint32_t)((io_get(TIM_CCR(tim, i + 1)) * period + old / 2) / old));
}

void hal_pwm_set(hal_pwm out, uint32_t hertz, uint32_t permille) {
    uint32_t tim = timer_on(out.timer), n = out.channel;
    uint32_t enable = BIT(4 * (n - 1) + (out.complementary ? 2 : 0)), shift = 8 * ((n - 1) & 1);
    bool runs = io_get(TIM_CR1(tim)) & TIM_CEN;

    /* A period that begins between two of these writes would have the wrong mixture. The timers of
     * this driver count upwards only and repeat nothing, so one that is left out is made up for by the next. */
    io_set(TIM_CR1(tim), TIM_ARPE | TIM_UDIS | TIM_URS);
    uint32_t steps = 0; /* high */
    if (hertz) {        /* also without a pulse: from reset on, the period of a timer of 32 bits lasts 51 s */
        uint32_t clock = timer_hertz(out.timer);
        uint32_t cycles = (clock + hertz / 2) / hertz, divider = cycles / 65536;
        uint32_t period = (cycles + divider / 2) / (divider + 1);
        steps = permille >= 1000 ? period : (uint32_t)(((uint64_t)period * permille + 500) / 1000);
        keep_duties(tim, (uint64_t)io_get(TIM_ARR(tim)) + 1, period);
        io_put(TIM_PSC(tim), divider);
        io_put(TIM_ARR(tim), period - 1);
    }
    io_change(TIM_CCMR(tim, n), 0xffu << shift, TIM_PWM1_PRELOADED << shift);
    if (!(io_get(TIM_CCER(tim)) & enable)) { /* low at first, as nothing has been compared with yet */
        io_set(TIM_CCER(tim), enable);
        pin_signal(out.out, PUSH_PULL, NO_PULL);
    }
    if (!runs) { /* A first period without a pulse; then the first one is whole. */
        io_clear(TIM_CR1(tim), TIM_UDIS);
        io_put(TIM_EGR(tim), TIM_UG);
        timer_drives(out.timer);
    }
    io_put(TIM_CCR(tim, n), steps);
    /* Without a period it stands still, or the first one that it gets would wait for the end of that. */
    io_change(TIM_CR1(tim), TIM_UDIS, hertz || runs ? TIM_CEN : 0);
}
