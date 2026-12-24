/* STM32G431xB: 128 KiB of flash, of which hal_store.c has the last 4; SRAM1, SRAM2 and the CCM RAM, 32 KiB in one piece (RM table 3) */
MEMORY {
    FLASH (rx)  : ORIGIN = 0x08000000, LENGTH = 124K
    RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 32K
}
INCLUDE sections.ld
