/* hal_half.h - a serial port on which one talks at a time: one wire for bus servos, or RS-485.
 *
 * `mcu.half(servos)` becomes BOARD_SERVOS, made by HAL_HALF(data, unit): one pin that sends and
 * receives. With a transceiver between, the source has `mcu.uart(line)` and `mcu.out(dir)`, and
 * HAL_HALF_OF(BOARD_LINE) is the handle. Between messages nobody drives the line, so it needs a
 * resistor to the supply, or RS-485 its bias.
 */
#ifndef HAL_HALF_H
#define HAL_HALF_H

#include "hal.h"
#ifndef HAL_HAS_HALF
#error "this chip has no half-duplex serial port"
#endif

/* 8 data bits, no parity, one stop bit, until hal_half_format() says otherwise. `direction` is high while this chip
 * sends; HAL_NO_PIN if there is none. HAL_ERANGE: the chip cannot make this rate to 1 %. */
int hal_half_init(hal_half port, uint32_t baud, hal_pin direction);
/* Returns when the last stop bit is out and the line is released, 2 us later at most unless an
 * interrupt comes between: the answer may follow at once. What it sent is never received. */
void hal_half_write(hal_half port, const void *data, size_t n);
/* Next received byte, or -1. As many wait as for hal_uart_get(). */
int hal_half_get(hal_half port);
/* As hal_uart_format() and hal_uart_damaged() */
int hal_half_format(hal_half port, char parity, int stop_bits);
uint32_t hal_half_damaged(hal_half port);

#endif
