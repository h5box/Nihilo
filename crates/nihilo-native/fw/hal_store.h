/* hal_store.h - one block of settings that outlasts a loss of supply, in the chip's own flash.
 *
 * The block holds up to HAL_STORE_BYTES. Flash bears some ten thousand writes: this is for what a
 * user sets, not for what changes all the time.
 */
#ifndef HAL_STORE_H
#define HAL_STORE_H

#include "hal.h"
#ifndef HAL_HAS_STORE
#error "this chip has no flash to spare"
#endif

/* The block written last. HAL_EDATA: there is none of this length, and `to` is unchanged. */
int hal_store_read(void *to, size_t n);
/* Writes beside the old block and reads it back before it counts. If the supply fails meanwhile the
 * next read finds the old block or the new one, never a mixture. HAL_EDATA: the flash did not take
 * it, the old one still counts. HAL_ERANGE: too long.
 *
 * Takes up to HAL_STORE_MS. With one bank of flash the core stands still for all that time and
 * serves no interrupt: switch motors off before, and give the watchdog longer than that. */
int hal_store_write(const void *from, size_t n);

#endif
