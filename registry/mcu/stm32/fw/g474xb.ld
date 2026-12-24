/* STM32G474xB: the first bank of the flash, 64 KiB, of which hal_store.c has the last 4; the second one
 * lies apart, at 0x08040000 (RM table 7). SRAM1, SRAM2 and the CCM RAM, 128 KiB in one piece (RM table 3) */
MEMORY {
    FLASH (rx)  : ORIGIN = 0x08000000, LENGTH = 60K
    RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 128K
}
INCLUDE sections.ld
