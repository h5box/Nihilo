/* Repro 08-19: Exact esp-hal PeriodicTimer::start() sequence
 * (esp-hal/src/timer/mod.rs:396-409, src/timer/systimer.rs:483-687) on TARGET2:
 * 1. Stop TARGET2 (WORK_EN=0), clear interrupt.
 * 2. enable_auto_reload(true): sets PERIOD_MODE=1 while period=0 and WORK_EN=0.
 * 3. load_value(10ms): writes PERIOD=160000, writes COMP2_LOAD=1, clears and
 *    re-sets PERIOD_MODE=1.
 * 4. start(): enables UNIT0_WORK_EN and TARGET2_WORK_EN.
 * Works cleanly on Espressif QEMU (5 ticks + "DONE"); faults in Nihilo at step 2. */
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define SYSTIMER_CONF   (*(volatile uint32_t *)0x60023000u)
#define SYSTIMER_T2CONF (*(volatile uint32_t *)0x6002303Cu)
#define SYSTIMER_C2LOAD (*(volatile uint32_t *)0x60023058u)
#define SYSTIMER_RAW    (*(volatile uint32_t *)0x60023068u)
#define SYSTIMER_CLR    (*(volatile uint32_t *)0x6002306Cu)

int main(void) {
    hal_init();
    hal_uart_init(BOARD_HOST, 115200);

    SYSTIMER_CONF &= ~(1u << 22);            /* stop TARGET2 */
    SYSTIMER_CLR = (1u << 2);
    SYSTIMER_T2CONF = (1u << 30);            /* enable_auto_reload(true) */
    SYSTIMER_T2CONF = (1u << 30) | 160000u;  /* set_period(10ms @ 16 MHz) */
    SYSTIMER_C2LOAD = 1u;                    /* latch period */
    SYSTIMER_T2CONF &= ~(1u << 30);          /* toggle PERIOD_MODE 0->1 */
    SYSTIMER_T2CONF |= (1u << 30);
    SYSTIMER_CONF |= (1u << 30) | (1u << 22);/* UNIT0_WORK_EN | TARGET2_WORK_EN */

    int ticks = 0;
    while (ticks < 5) {
        if (SYSTIMER_RAW & (1u << 2)) {
            SYSTIMER_CLR = (1u << 2);
            ticks++;
        }
    }
    hal_uart_puts(BOARD_HOST, "DONE\r\n");
    for (;;)
        hal_idle();
}
