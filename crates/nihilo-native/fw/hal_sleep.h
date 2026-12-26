/* hal_sleep.h - deep sleep, for devices that live on cells: the chip draws microamperes, and forgets nothing.
 *
 * hal_idle() and hal_sleep_ms() stop the core alone, and milliamperes remain. Here all fast clocks stop.
 */
#ifndef HAL_SLEEP_H
#define HAL_SLEEP_H

#include "hal.h"
#ifndef HAL_HAS_SLEEP
#error "this chip has no deep sleep yet"
#endif

/* Sleeps for at least `ms`, or until a pin of hal_pin_wakes() changes, and goes on behind the call. Returns the
 * milliseconds that have gone by; hal_millis() has moved on by as many. hal_mcu.h says how exact they are.
 *
 * RAM and all settings stay, and every pin keeps its level. Everything else stands still: an output of
 * hal_pwm_set() keeps the level that it just has, so give it a duty of 0 before; what hal_uart_write() has
 * been given still goes out, but what comes in is lost; CAN, USB and motors have to rest.
 * A watchdog counts on: sleep in pieces shorter than its time, and feed it in between.
 *
 * An input that nobody drives draws more than all the rest of the chip: give every pin without a wire
 * HAL_ANALOG or a pull. Not for interrupt handlers. */
uint32_t hal_sleep_deep(uint32_t ms);

/* From now on every change of this pin ends a deep sleep, or no longer does. A change between two sleeps makes
 * the second one return at once, so none is missed. The pin has to be an input. HAL_ERANGE: the pin of the same
 * number at another port does it already, and the chip can tell only one of them. The inputs of `mcu.in()` get pins of
 * different numbers as long as the chip has some that are free. */
int hal_pin_wakes(hal_pin pin, bool on);

#endif
