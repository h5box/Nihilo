/* rp2.h - what the drivers that the RP2040 shares with the RP2350 have to know of this chip. They lie in the package of
 * that one, which has a file of the same name. */
#ifndef RP2_H
#define RP2_H

#include "rp2040.h"

/* DS table 80 */
enum { IRQ_USBCTRL = 5, IRQ_PIO0_0 = 7, IRQ_PIO1_0 = 9, IRQ_UART0 = 20 };

/* The enables of the first interrupt of a PIO, DS 3.7 */
#define PIO_IRQ0_INTE 0x12c
/* The PIO whose machine 0 belongs to hal_pulses.c. Machine 1 makes the beat of hal_timer.h. */
#define PULSES_PIO 0x50200000u
enum { RESET_PULSES_PIO = RESET_PIO0, FUNCTION_PULSES_PIO = 6 };

/* A count of cycles of the core for waits, and how many have gone by since then: up to 2^24 */
static inline uint32_t cycles(void) {
    return ~io_get(SYST_CVR);
}
static inline uint32_t cycles_since(uint32_t then) {
    return (cycles() - then) & 0xffffff;
}

/* Whether EP_ABORT of the unit of USB works: not before the silicon B2, RP2040-E2. */
static inline bool usb_aborts(void) {
    return io_get(SYSINFO_CHIP_ID) >> 28 >= 2;
}

/* flash.c: erases a sector, or programs the 256 bytes of `page`, and leaves the flash as fast as it was. */
void flash_does(uint32_t at, const uint8_t *page);
/* A number that no two chips have in common: that of the flash, for an RP2040 has none */
uint64_t chip_number(void);

#endif
