/* rp2354a.ld - an RP2354A: 2 MiB of flash and all of its RAM as one piece, DS 2.2 and 4.2 */
MEMORY {
    FLASH (rx)  : ORIGIN = 0x10000000, LENGTH = 2M - 8K /* hal_store.h has the rest */
    RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 520K
}
REGION_ALIAS("FAST", RAM)
INCLUDE cortex.ld
