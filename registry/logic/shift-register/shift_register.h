/* Drivers for chains of 74HC595 (outputs) and 74HC165 (inputs) on any hal.h. They move the wires
 * themselves, so any pins will do. The first byte belongs to the chip next to the controller.
 *
 *     const shift_out leds = {.data = BOARD_DS, .clock = BOARD_SHCP, .latch = BOARD_STCP};
 *     shift_out_init(&leds);
 *     shift_out_write(&leds, (const uint8_t[]){0x01, 0x80}, 2);
 *
 * After power-up a 74HC595 shows anything until the first write. Where that hurts, hold OE high with
 * a resistor and let the controller pull it low afterwards.
 */
#ifndef SHIFT_REGISTER_H
#define SHIFT_REGISTER_H

#include "hal.h"

typedef struct {
    hal_pin data, clock, latch; /* DS, SHCP, STCP */
} shift_out;

void shift_out_init(const shift_out *chain);

/* Bit 0 goes to Q0. All outputs of all chips change together. */
void shift_out_write(const shift_out *chain, const uint8_t *bytes, int count);

typedef struct {
    hal_pin load, clock, data; /* PL, CP, Q7; CE is low */
} shift_in;

void shift_in_init(const shift_in *chain);

/* Bit 0 comes from D0. All inputs of all chips are taken at the same moment. */
void shift_in_read(const shift_in *chain, uint8_t *bytes, int count);

#endif
