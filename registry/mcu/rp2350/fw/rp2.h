/* rp2.h - what the drivers that the RP2350 shares with the RP2040 have to know of this chip. The package of the RP2040
 * has a file of the same name; the others are here. */
#ifndef RP2_H
#define RP2_H

#include "rp2350.h"

/* DS table 95 */
enum { IRQ_USBCTRL = 14, IRQ_PIO1_0 = 17, IRQ_UART0 = 33 };

/* The enables of the first interrupt of a PIO, DS 11.7 */
#define PIO_IRQ0_INTE 0x170
/* The PIO whose machine 0 belongs to hal_pulses.c */
#define PULSES_PIO 0x50400000u
enum { RESET_PULSES_PIO = 13, FUNCTION_PULSES_PIO = 8 };

/* A count of cycles of the core for waits, and how many have gone by since then */
static inline uint32_t cycles(void) {
    return io_get(DWT_CYCCNT);
}
static inline uint32_t cycles_since(uint32_t then) {
    return cycles() - then;
}

/* Whether EP_ABORT of the unit of USB works */
static inline bool usb_aborts(void) {
    return true;
}

/* flash.c: erases a sector, or programs the 256 bytes of `page`, and leaves the flash as fast as it was. */
void flash_does(uint32_t at, const uint8_t *page);
/* A number that no two chips have in common, or 0 if it cannot be had */
uint64_t chip_number(void);

#endif
