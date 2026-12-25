/* The last 16 KiB stand for memory beside the core. */
MEMORY {
    FLASH (rx)  : ORIGIN = 0x10000000, LENGTH = 256K
    RAM   (rwx) : ORIGIN = 0x38000000, LENGTH = 48K
    FAST  (rwx) : ORIGIN = 0x3800c000, LENGTH = 16K
}
INCLUDE cortex.ld
