/* STM32G031x8: 64 KiB of flash, of which hal_store.c has the last 4; 8 KiB of RAM (RM0444 table 5) */
MEMORY {
    FLASH (rx)  : ORIGIN = 0x08000000, LENGTH = 60K
    RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 8K
}
INCLUDE sections.ld
