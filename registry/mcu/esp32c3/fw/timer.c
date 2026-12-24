/* timer.c - hal_timer.h for the ESP32-C3: target 2 of the system timer, in period mode (TRM 10.5.3). */
#include "hal_timer.h"
#include "irq.h"

enum { PERIOD_MAX = (1 << 26) - 1 };

static struct {
    void (*tick)(void *context);
    void *context;
} beat;

static void on_beat(void) {
    beat.tick(beat.context);
    /* What came due meanwhile is left out. */
    SYSTIMER_INT_CLR = BIT(BEAT);
}

int hal_every(uint32_t hertz, void (*tick)(void *context), void *context) {
    uint32_t period = hertz ? (uint32_t)(((uint64_t)SYSTIMER_HERTZ + hertz / 2) / hertz) : 0;
    int64_t off = (int64_t)hertz * period - SYSTIMER_HERTZ;
    if (hertz && (!period || (off < 0 ? -off : off) * 1000 > SYSTIMER_HERTZ))
        return HAL_ERANGE;
    uint32_t before = hal_irq_off();
    SYSTIMER_CONF &= ~TARGET_WORK_EN(BEAT);
    SYSTIMER_INT_ENA &= ~BIT(BEAT);
    SYSTIMER_INT_CLR = BIT(BEAT);
    if (hertz) {
        _Static_assert(SYSTIMER_HERTZ <= PERIOD_MAX, "one beat a second fits");
        beat.tick = tick;
        beat.context = context;
        SYSTIMER_TARGET_CONF(BEAT) = period;
        SYSTIMER_COMP_LOAD(BEAT) = 1;
        SYSTIMER_TARGET_CONF(BEAT) = period | PERIOD_MODE;
        SYSTIMER_CONF |= TARGET_WORK_EN(BEAT);
        SYSTIMER_INT_ENA |= BIT(BEAT);
        hal_irq(IRQ_TICK, SOURCE_SYSTIMER0 + BEAT, on_beat);
    }
    hal_irq_on(before);
    return HAL_OK;
}

uint32_t hal_cycles(void) {
    return cycles_now();
}

uint32_t hal_cycles_hertz(void) {
    return 80000000;
}
