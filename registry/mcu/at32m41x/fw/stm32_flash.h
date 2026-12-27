/* stm32_flash.h - the flash of an AT32M41x as hal_store.c sees it. */
#ifndef STM32_FLASH_H
#define STM32_FLASH_H

#include <stdint.h>

/* The last four sectors of 1 KiB, two for each block */
#define STORE_BEGINS 0x0801f000u
#define SECTOR_BYTES 2048u
#define PLACE_BYTES 2048u
#define PLACES_OF_SECTOR 1

/* Takes the lock off, and puts it on. */
void flash_opens(void);
void flash_closes(void);
/* The SECTOR_BYTES that begin at this address; the core stands still meanwhile. */
void flash_erases(uint32_t at);
/* From here on flash_word() programs, one word at a time. */
void flash_programs(void);
void flash_word(uint32_t at, uint32_t word);

#endif
