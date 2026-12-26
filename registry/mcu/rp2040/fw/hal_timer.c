/* hal_timer.c - hal_timer.h for the RP2040. TIMER only knows whole microseconds, so machine 1 of PIO0 counts cycles
 * (DS 3); hal_pulses.c has the machine 0 and the lower part of the memory for programs. */
#include "hal_timer.h"
#include "rp2.h"

#define PIO0 PULSES_PIO
#define PIO_CTRL (PIO0 + 0x00)
#define PIO_TXF1 (PIO0 + 0x14)
#define PIO_IRQ (PIO0 + 0x30)
#define PIO_CODE(n) (PIO0 + 0x48 + 4 * (n))
#define PIO_CLKDIV1 (PIO0 + 0xe0)
#define PIO_EXECCTRL1 (PIO0 + 0xe4)
#define PIO_SHIFTCTRL1 (PIO0 + 0xe8)
#define PIO_INSTR1 (PIO0 + 0xf0)
#define PIO_INTE (PIO0 + PIO_IRQ0_INTE)
#define ENABLED BIT(1) /* in CTRL, of machine 1 */
#define RESTARTS (BIT(5) | BIT(9))
#define BEATS BIT(1)      /* the flag that the machine sets */
#define BEATS_INTE BIT(9) /* and what lets it interrupt */
enum { FIRST = 29, LAST = 31, SHORTEST = 1000 };

static struct {
    void (*tick)(void *context);
    void *context;
} beat;

int hal_every(uint32_t hertz, void (*tick)(void *context), void *context) {
    static const uint32_t program[] = {
        0xc001,        /* irq set 1 */
        0xa022,        /* mov x, y */
        0x0040 | LAST, /* jmp x--, to itself: y + 1 cycles */
    };
    uint32_t period = hertz ? (HERTZ + hertz / 2) / hertz : 0;
    int64_t off = (int64_t)hertz * period - HERTZ;
    if (hertz && (period < SHORTEST || (off < 0 ? -off : off) * 1000 > HERTZ))
        return HAL_ERANGE;
    if (io_get(RESETS_RESET) & BIT(RESET_PIO0))
        block_on(RESET_PIO0);
    uint32_t old = io_irq_off(); /* the beat before this one must not find half of it */
    io_clear(PIO_CTRL, ENABLED);
    io_put(PIO_IRQ, BEATS);
    beat.tick = NULL;
    if (hertz) {
        beat.tick = tick;
        beat.context = context;
        for (uint32_t n = FIRST; n <= LAST; n++)
            io_put(PIO_CODE(n), program[n - FIRST]);
        io_put(PIO_CLKDIV1, 1u << 16);
        io_put(PIO_EXECCTRL1, LAST << 12 | FIRST << 7);
        io_put(PIO_SHIFTCTRL1, BIT(30)); /* a change of this empties the FIFO */
        io_put(PIO_SHIFTCTRL1, 0);
        io_set(PIO_CTRL, RESTARTS);
        io_put(PIO_TXF1, period - 3);
        io_put(PIO_INSTR1, 0x80a0); /* pull */
        io_put(PIO_INSTR1, 0xa047); /* mov y, osr */
        io_put(PIO_INSTR1, FIRST + 1);
        io_set(PIO_INTE, BEATS_INTE);
        irq_enable(IRQ_PIO0_0, FIRST_BEAT);
        io_set(PIO_CTRL, ENABLED);
    }
    io_irq_restore(old);
    return HAL_OK;
}

/* What comes due while the program still works on the last one is a single flag: it is left out. */
void PIO0_IRQ_0_IRQHandler(void);
void PIO0_IRQ_0_IRQHandler(void) {
    if (!beat.tick || !(io_get(PIO_IRQ) & BEATS))
        return;
    beat.tick(beat.context);
    io_put(PIO_IRQ, BEATS);
    io_barrier();
}
