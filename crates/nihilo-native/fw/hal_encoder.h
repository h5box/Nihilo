/* hal_encoder.h - a timer that counts the steps of a quadrature encoder without the core.
 *
 * `mcu.encoder(wheel)` becomes BOARD_WHEEL, made by HAL_ENCODER(a, b, unit). An index line is an
 * ordinary input.
 */
#ifndef HAL_ENCODER_H
#define HAL_ENCODER_H

#include "hal.h"
#ifndef HAL_HAS_ENCODER
#error "this chip has no quadrature counter"
#endif

/* `counts` in one turn: every edge of both lines counts, which makes four times the lines of the
 * disc. Starts at 0. HAL_ERANGE: more than this timer can hold. */
int hal_encoder_init(hal_encoder encoder, uint32_t counts);
/* 0..counts - 1 and around again; upwards while `a` leads `b`. */
uint32_t hal_encoder_read(hal_encoder encoder);

#endif
