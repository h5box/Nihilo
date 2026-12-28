/* hal_timer.c - hal_timer.h and hal_encoder.h for the STM32F4. RM is RM0090 Rev 23. */
#include "hal_timer.h"
#include "hal_encoder.h"
#include <stm32.h>

#ifdef HAL_HAS_TIMER
static struct {
    void (*tick)(void *context);
    void *context;
} beat;
#define BEAT_HERTZ TIMER_HERTZ(0)

int hal_every(uint32_t hertz, void (*tick)(void *context), void *context) {
    if (!hertz) {
        if (beat.tick)
            timer_fresh(HAL_BEAT);
        beat.tick = NULL;
        return HAL_OK;
    }
    uint32_t cycles = (BEAT_HERTZ + hertz / 2) / hertz, divider = cycles / 65536 + 1;
    uint32_t period = (cycles + divider / 2) / divider;
    int64_t off = (int64_t)hertz * divider * period - BEAT_HERTZ;
    if (period < 2 || (off < 0 ? -off : off) * 1000 > BEAT_HERTZ)
        return HAL_ERANGE;
    uint32_t old = io_irq_off(); /* the beat before this one must not find half of it */
    uint32_t tim = timer_fresh(HAL_BEAT);
    beat.tick = tick;
    beat.context = context;
    io_put(TIM_PSC(tim), divider - 1);
    io_put(TIM_ARR(tim), period - 1);
    io_put(TIM_CR1(tim), TIM_URS);
    io_put(TIM_EGR(tim), TIM_UG); /* takes the prescaler over, RM 20.3.1 */
    io_put(TIM_DIER(tim), TIM_UIF);
    irq_enable(IRQ_BEAT, FIRST_BEAT);
    io_put(TIM_CR1(tim), TIM_URS | TIM_CEN);
    io_irq_restore(old);
    return HAL_OK;
}

void BEAT_IRQHandler(void);
void BEAT_IRQHandler(void) {
    beat.tick(beat.context);
    /* What came due meanwhile is left out; it may be over that tick() ended the beat. */
    if (beat.tick)
        io_put(TIM_SR(BEAT), 0);
    io_barrier();
}
#endif

int hal_encoder_init(hal_encoder encoder, uint32_t counts) {
    if (counts < 2 || (counts > 65536 && !IS_WIDE(encoder.timer)))
        return HAL_ERANGE;
    uint32_t tim = timer_fresh(encoder.timer);
    io_put(TIM_ARR(tim), counts - 1);
    io_put(TIM_CCMR(tim, 1), 0x3131); /* a level has to stay for 8 cycles */
    io_put(TIM_SMCR(tim), 3);         /* RM 18.3.12: every edge of both */
    pin_signal(encoder.a, LISTENS, NO_PULL);
    pin_signal(encoder.b, LISTENS, NO_PULL);
    hal_delay_us(1); /* the filters see the lines as they are */
    io_put(TIM_CNT(tim), 0);
    io_put(TIM_CR1(tim), TIM_CEN);
    return HAL_OK;
}

uint32_t hal_encoder_read(hal_encoder encoder) {
    return io_get(TIM_CNT(timer_on(encoder.timer)));
}
