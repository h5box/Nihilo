/* hal_timer.c - hal_timer.h for the RP2350: TIMER1, which counts clk_sys here (DS 12.8.4, SOURCE). */
#include "hal_timer.h"
#include "rp2350.h"

#define IRQ_TIMER1_0 4

static struct {
    void (*tick)(void *context);
    void *context;
    uint32_t cycles, next;
} beat;

int hal_every(uint32_t hertz, void (*tick)(void *context), void *context) {
    uint32_t cycles = hertz ? (HERTZ + hertz / 2) / hertz : 0;
    int64_t off = (int64_t)hertz * cycles - HERTZ;
    if (hertz && (cycles < 1000 || (off < 0 ? -off : off) * 1000 > HERTZ))
        return HAL_ERANGE;
    uint32_t old = io_irq_off(); /* the beat before this one must not find half of it */
    io_set(RESETS_RESET, BIT(RESET_TIMER1));
    beat.tick = NULL;
    if (hertz) {
        block_on(RESET_TIMER1);
        io_put(TIMER_SOURCE(TIMER1), 1);
        beat.tick = tick;
        beat.context = context;
        beat.cycles = cycles;
        beat.next = io_get(TIMER_RAWL(TIMER1)) + cycles;
        io_put(TIMER_ALARM(TIMER1, 0), beat.next);
        io_put(TIMER_INTE(TIMER1), 1);
        irq_enable(IRQ_TIMER1_0, FIRST_BEAT);
    }
    io_irq_restore(old);
    return HAL_OK;
}

void TIMER1_IRQ_0_IRQHandler(void);
void TIMER1_IRQ_0_IRQHandler(void) {
    if (!beat.tick)
        return;
    io_put(TIMER_INTR(TIMER1), 1);
    beat.tick(beat.context);
    if (!beat.tick) /* it has ended the beat */
        return;
    /* What came due meanwhile is left out. An alarm only fires at its very cycle, so it is set far enough ahead. */
    uint32_t old = io_irq_off(), late = io_get(TIMER_RAWL(TIMER1)) - beat.next, room = 100;
    beat.next += ((late + room) / beat.cycles + 1) * beat.cycles;
    io_put(TIMER_ALARM(TIMER1, 0), beat.next);
    io_irq_restore(old);
}
