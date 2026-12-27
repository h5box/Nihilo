/* stm32_flash.h - the flash of the STM32F405 as hal_store.c sees it. */
#ifndef STM32_FLASH_H
#define STM32_FLASH_H

#include <stdint.h>

/* The last two sectors, 10 and 11; places for four blocks in each */
#define STORE_BEGINS 0x080c0000u
#define SECTOR_BYTES 0x20000u
#define PLACE_BYTES 2048u
#define PLACES_OF_SECTOR 4

/* Takes the lock off, and puts it on. */
void flash_opens(void);
void flash_closes(void);
/* The sector that begins at this address; the core stands still meanwhile. */
void flash_erases(uint32_t at);
/* From here on flash_word() programs, one word at a time. */
void flash_programs(void);
void flash_word(uint32_t at, uint32_t word);

#endif
