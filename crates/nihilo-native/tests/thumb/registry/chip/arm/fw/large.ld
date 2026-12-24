/* The last 16 KiB stand for memory beside the core. */
MEMORY {
    FLASH (rx)  : ORIGIN = 0x00000000, LENGTH = 256K
    RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 48K
    FAST  (rwx) : ORIGIN = 0x2000c000, LENGTH = 16K
}
INCLUDE cortex.ld
