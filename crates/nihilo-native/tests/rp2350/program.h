/* program.h - the drivers of the package on this computer, with the model as their chip.
 *
 * An access to a register takes ACCESS cycles of the core; what lies between takes none. Handlers
 * run when the core takes their interrupt, nested as it says. So a test sees whether a driver sets
 * the registers right and in which order things happen, not how fast it is.
 */
#ifndef PROGRAM_H
#define PROGRAM_H

#include "rig.h"

#include "hal.h"

enum { ACCESS = 3 };
/* By the function 11, which only this chip has */
#define RIG_UART1 HAL_UART(GPIO6, GPIO7, UART1)
#define RIG_UART1_TX PIN_GPIO6
#define RIG_UART1_RX PIN_GPIO7

/* Switches the chip on and calls hal_init(). */
void program_start(void);
/* main() has nothing to do for a while; interrupts are served. */
void program_runs(nh_time t);
void program_runs_to(nh_time t);
/* Cycles that code takes */
void program_works(uint32_t cycles);
/* Calls f(); after `t` the supply fails. True if f() had come to its end. */
bool program_cut(void (*f)(void), nh_time t);
/* The supply is back after a second, and the program starts again. */
void program_again(void);

#endif
