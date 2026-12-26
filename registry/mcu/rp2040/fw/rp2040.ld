/* rp2040.ld - an RP2040 with 2 MiB of flash and all of its RAM as one piece, DS 2.2 and 2.6 */
MEMORY {
    BOOT2 (rx)  : ORIGIN = 0x10000000, LENGTH = 256
    FLASH (rx)  : ORIGIN = 0x10000100, LENGTH = 2M - 256 - 8K /* hal_store.h has the rest */
    RAM   (rwx) : ORIGIN = 0x20000000, LENGTH = 264K
}
REGION_ALIAS("FAST", RAM)
SECTIONS {
    .boot2 : { KEEP(*(.boot2)) } > BOOT2
    ASSERT(SIZEOF(.boot2) == 256, "the ROM reads 256 bytes of boot2 with their checksum")
}
INCLUDE cortex.ld
