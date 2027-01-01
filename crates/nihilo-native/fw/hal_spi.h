/* hal_spi.h - SPI controller: this chip gives the clock, the part whose select line is low
 * answers.
 *
 * `mcu.spi(enc)` becomes BOARD_ENC, made by HAL_SPI(sck, mosi, miso, unit), and its `cs`, if that
 * is wired, the pin BOARD_ENC_CS; the select line of a further part is an ordinary `out`. All of
 * them have to be outputs and high before the first transfer, or two parts answer at once. A bus
 * belongs to main() or to one interrupt, not to both.
 *
 * Of `mosi` and `miso` one may lead nowhere, as with a display that says nothing. It has no pin
 * then, HAL_NO_PIN stands in its place, and what would come in on it means nothing.
 */
#ifndef HAL_SPI_H
#define HAL_SPI_H

#include "hal.h"
#ifndef HAL_HAS_SPI
#error "this chip has no SPI controller"
#endif

/* The clock is the fastest that the chip can make and that is not above `hertz`; HAL_ERANGE if
 * there is none. Modes are those of the datasheets: the clock rests low in 0 and 1, high in 2 and
 * 3; bits are read at its rising edge in 0 and 3, at its falling edge in 1 and 2. The most
 * significant bit goes first. May be called again between two transfers, for a part that wants
 * other numbers. */
int hal_spi_init(hal_spi bus, uint32_t hertz, int mode);
/* How long at least the select line is low before the first and after the last edge of the clock,
 * and high between two transfers. Half a period of the clock if nobody says anything. */
void hal_spi_gap(hal_spi bus, uint32_t ns);

/* Sends n bytes and receives as many, `select` being low all the while. With NULL for `out` it
 * sends zeros, with NULL for `in` it drops what comes; both may be the same memory. HAL_NO_PIN,
 * from hal_mcu.h, leaves the select lines alone, for a transfer in pieces. */
void hal_spi_exchange(hal_spi bus, hal_pin select, const uint8_t *out, uint8_t *in, size_t n);
/* One word of 16 bits, for interrupts: takes no longer than its bits, the gaps and some 30
 * instructions. */
uint16_t hal_spi_exchange16(hal_spi bus, hal_pin select, uint16_t out);

#endif
