/* hal_timer.h - a steady beat for control loops, and a clock for the time that code takes. */
#ifndef HAL_TIMER_H
#define HAL_TIMER_H

#include "hal.h"
#ifndef HAL_HAS_TIMER
#error "this chip has no timer to spare"
#endif

/* Calls tick(context) `hertz` times a second from an interrupt, first after one period. It
 * interrupts main() and is itself interrupted by received bytes and by the callback of
 * hal_motor.h. A beat that is due while tick() still runs is left out. There is one such beat: a
 * further call takes its place, one with 0 hertz ends it. HAL_ERANGE: the chip cannot make this
 * frequency to 0.1 %. */
int hal_every(uint32_t hertz, void (*tick)(void *context), void *context);

/* Cycles of the core, hal_cycles_hertz() in a second; wraps around. The difference of two readings
 * is right if less than one round and no sleep lie between them. */
uint32_t hal_cycles(void);
uint32_t hal_cycles_hertz(void);

#endif
