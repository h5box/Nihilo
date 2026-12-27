/* AT32M412xB and AT32M416xB: 128 KiB of flash, of which hal_store.h has the last 4, and 16 KiB of RAM (RM table 2-1) */
MEMORY {
    FLASH (rx)  : ORIGIN = 0x08000000, LENGTH = 124K
    RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 16K
}
REGION_ALIAS("FAST", RAM)
INCLUDE cortex.ld
