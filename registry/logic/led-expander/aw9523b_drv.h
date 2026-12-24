/* Driver for the AW9523B on any hal.h. Pins are bits: 0 to 7 are P0_0 to P0_7, 8 to 15 are P1_0 to P1_7.
 * All return 0 or a negative HAL_E* code. */
#ifndef AW9523B_DRV_H
#define AW9523B_DRV_H

#include "hal.h"

/* All registers as after power-up. HAL_EDATA: somebody else answers there. RSTN must be high. */
int aw9523b_start(hal_i2c bus, uint8_t address);
/* `which` become inputs; the others that are not LEDs drive. */
int aw9523b_inputs(hal_i2c bus, uint8_t address, uint16_t which);
int aw9523b_write(hal_i2c bus, uint8_t address, uint16_t pins);
/* Ends an interrupt, too. */
int aw9523b_read(hal_i2c bus, uint8_t address, uint16_t *pins);
/* `which` drive LEDs, dark until aw9523b_led(). Before aw9523b_write(): a pin that is still an output and
 * goes low sinks all that its LED lets through. */
int aw9523b_leds(hal_i2c bus, uint8_t address, uint16_t which);
/* 0 to 255, in steps of 37 mA / 255. */
int aw9523b_led(hal_i2c bus, uint8_t address, int pin, uint8_t level);

#endif
