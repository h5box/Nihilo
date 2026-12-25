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

/* Switches the chip on and calls hal_init(). */
void program_start(void);
/* Calls f, and the supply fails after `t`. True if f has returned before. It is off then. */
bool program_cut(void (*f)(void), nh_time t);
/* The supply is back, and hal_init() is called again. Variables keep their values, for they are those
 * of the test. */
void program_again(void);
/* For programs that begin with the reset of a chip: calls f, without hal_init(). It ends where f returns, where
 * the chip is reset, whose core then runs again, or where f starts another program by io_launch(). */
typedef enum { PROGRAM_RETURNED, PROGRAM_RESET, PROGRAM_LAUNCHED, PROGRAM_CUT } program_end;
program_end program_runs_until(void (*f)(void));
/* The supply fails at that time, during such a call; the program begins again with rig_on(). */
void program_cut_at(nh_time t);
/* The vectors that io_launch() was given last */
uint32_t program_launched(void);
/* Whose handlers these are; if a test has none, those of the drivers */
typedef void program_handler(void);
extern program_handler *(*program_vectors)(int irq);

/* main() has nothing to do for a while; interrupts are served. */
void program_runs(nh_time t);
void program_runs_to(nh_time t);
/* Cycles that code takes */
void program_works(uint32_t cycles);

/* RAM that a DMA controller can reach, instead of variables of the test */
void *program_ram(uint32_t bytes);

#endif
