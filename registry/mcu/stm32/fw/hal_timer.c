/* hal_timer.c - hal_timer.h and hal_encoder.h for the STM32G4. RM is RM0440 Rev 8. */
#include "hal_timer.h"
#include "hal_encoder.h"
#include "stm32.h"

static struct {
    void (*tick)(void *context);
    void *context;
} beat;
#define TIM7 0x40001400u

/* The timer as after a reset, and nothing left of what it asked for: with interrupts off. */
static uint32_t beat_fresh(void) {
    uint32_t tim = timer_fresh(HAL_TIM7);
    io_put(NVIC_ICPR(IRQ_TIM7), BIT(IRQ_TIM7 & 31));
    return tim;
}

int hal_every(uint32_t hertz, void (*tick)(void *context), void *context) {
    if (!hertz) {
        uint32_t old = io_irq_off();
        if (beat.tick)
            beat_fresh();
        beat.tick = NULL;
        io_irq_restore(old);
        return HAL_OK;
    }
    uint32_t cycles = (HERTZ + hertz / 2) / hertz, divider = cycles / 65536 + 1;
    uint32_t period = (cycles + divider / 2) / divider;
    int64_t off = (int64_t)hertz * divider * period - HERTZ;
    if (period < 2 || (off < 0 ? -off : off) * 1000 > HERTZ)
        return HAL_ERANGE;
    uint32_t old = io_irq_off(); /* the beat before this one must not find half of it */
    uint32_t tim = beat_fresh();
    beat.tick = tick;
    beat.context = context;
    io_put(TIM_PSC(tim), divider - 1);
    io_put(TIM_ARR(tim), period - 1);
    io_put(TIM_CR1(tim), TIM_URS);
    io_put(TIM_EGR(tim), TIM_UG); /* takes the prescaler over, RM 30.3.1 */
    io_put(TIM_DIER(tim), TIM_UIF);
    irq_enable(IRQ_TIM7, FIRST_BEAT);
    io_put(TIM_CR1(tim), TIM_URS | TIM_CEN);
    io_irq_restore(old);
    return HAL_OK;
}

void TIM7_IRQHandler(void);
void TIM7_IRQHandler(void) {
    beat.tick(beat.context);
    /* What came due meanwhile is left out; it may be over that tick() ended the beat. */
    if (beat.tick)
        io_put(TIM_SR(TIM7), 0);
    io_barrier();
}

int hal_encoder_init(hal_encoder encoder, uint32_t counts) {
    if (counts < 2 || (counts > 65536 && encoder.timer != HAL_TIM2 && encoder.timer != HAL_TIM5))
        return HAL_ERANGE;
    uint32_t tim = timer_fresh(encoder.timer);
    io_put(TIM_ARR(tim), counts - 1);
    io_put(TIM_CCMR(tim, 1), 0x3131); /* a level has to stay for 8 cycles */
    io_put(TIM_SMCR(tim), 3);         /* RM 29.4.18: every edge of both */
    pin_signal(encoder.a, PUSH_PULL, NO_PULL);
    pin_signal(encoder.b, PUSH_PULL, NO_PULL);
    hal_delay_us(1); /* the filters see the lines as they are */
    io_put(TIM_CNT(tim), 0);
    io_put(TIM_CR1(tim), TIM_CEN);
    return HAL_OK;
}

uint32_t hal_encoder_read(hal_encoder encoder) {
    return io_get(TIM_CNT(timer_on(encoder.timer)));
}
