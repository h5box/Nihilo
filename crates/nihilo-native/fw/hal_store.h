/* hal_store.h - one block of settings that outlasts a loss of supply, in the chip's own flash.
 *
 * The block holds up to HAL_STORE_BYTES. Flash bears some ten thousand writes: this is for what a
 * user sets, not for what changes all the time.
 *
 * It stays where it is, and looks as it does, in every later Nihilo: a device that gets a new program keeps what was
 * set. The linker lets no program reach into it. Whoever writes the whole chip with a tool of their own has to leave
 * these places out. Blocks take turns between them:
 *
 *     STM32G431            0x0801f000 and 0x0801f800, 2 KiB each
 *     STM32G474 STM32G031  0x0800f000 and 0x0800f800, 2 KiB each, also if the chip has more flash behind them
 *     STM32F405            0x080c0000 and 0x080e0000, 8 KiB of each of these two sectors
 *     AT32M412 AT32M416    0x0801f000 and 0x0801f800, 2 KiB each
 *     RP2354A RP2040       0x101fe000 and 0x101ff000, 4 KiB each
 *     ESP32C3              0x423fe000 and 0x423ff000, which is 0x3fe000 and 0x3ff000 of its flash, 4 KiB each
 *
 * What the block means is the program's own affair: put a number of its version in front of it, and a later program
 * can tell an old block. A block of another length than asked for is never given.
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
