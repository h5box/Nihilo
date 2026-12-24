/* hal_i2s.h - sound over I2S: this chip gives the clocks, amplifiers take what it plays, microphones answer.
 *
 * `mcu.i2s(sound)` becomes BOARD_SOUND, made by HAL_I2S(bck, ws, play, record, unit).
 *
 * A frame is two numbers, first the left channel and then the right one, each from -2^31 to 2^31 - 1 whatever the
 * parts make of it: one with 16 bits takes the upper 16. On the wire each has 32 bits after Philips, the most
 * significant first and one bit late, so the clock of the bits is 64 times the rate; many parts need no other one.
 *
 * Both directions run all the time, whether anybody asks for them or not. Somebody who plays nothing hears silence.
 */
#ifndef HAL_I2S_H
#define HAL_I2S_H

#include "hal.h"
#ifndef HAL_HAS_I2S
#error "this chip has no I2S"
#endif

/* `hertz` frames in a second, exactly; HAL_ERANGE if the chip cannot make that. May be called again for another
 * rate; what waits is lost then. */
int hal_i2s_init(hal_i2s bus, uint32_t hertz);

/* Has n frames played behind those that wait already, and says how many of them it has taken: it does not wait
 * for room, so begin with the rest later. HAL_I2S_WAIT frames wait at least when it takes no more. The first one
 * after a silence is heard some HAL_I2S_LATE frames later at the latest. */
size_t hal_i2s_play(hal_i2s bus, const int32_t *frames, size_t n);

/* Up to n frames of those that have been recorded, the oldest first, and how many there were. They come in groups,
 * HAL_I2S_LATE at the most behind. HAL_I2S_WAIT frames wait at least; when more come the oldest are lost. */
size_t hal_i2s_record(hal_i2s bus, int32_t *frames, size_t n);
/* How many recorded frames have been lost since the start, for nobody took them in time */
uint32_t hal_i2s_lost(hal_i2s bus);

#endif
