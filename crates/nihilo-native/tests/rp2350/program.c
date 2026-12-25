#include "program.h"

#include <rp2350_io.h>

#define HANDLERS(H)                                                                                                    \
    H(TIMER0_IRQ_0_IRQHandler, 0)                                                                                      \
    H(TIMER1_IRQ_0_IRQHandler, 4)                                                                                      \
    H(UART0_IRQ_IRQHandler, 33)                                                                                        \
    H(UART1_IRQ_IRQHandler, 34)
#include "../bench/cortex_program.c"

void program_start(void) {
    running = NO_HANDLER;
    rig_start();
    rig_ram(); /* and the state stays where it is: moving its 520 KiB for each callback takes minutes */
    hal_init();
}
