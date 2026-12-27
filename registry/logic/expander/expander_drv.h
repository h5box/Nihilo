/* Drivers for pins on I2C, on any hal.h: PCF8574, TCA9535, TCA9555, MCP23017.
 *
 * Bit 0 is P0, P00 or GPA0; bit 8 is P10 or GPB0. All return 0 or a negative HAL_E* code. The chips
 * keep their state while the controller starts anew, so set all of it at the start. */
#ifndef EXPANDER_DRV_H
#define EXPANDER_DRV_H

#include "hal.h"

/* A 1 lets go of the pin, which a weak pull-up then holds: it is written to pins that are read. */
int pcf8574_write(hal_i2c bus, uint8_t address, uint8_t pins);
int pcf8574_read(hal_i2c bus, uint8_t address, uint8_t *pins);

/* First what the outputs shall be, then which pins are inputs: so no output starts wrong. */
int tca9555_write(hal_i2c bus, uint8_t address, uint16_t pins);
int tca9555_inputs(hal_i2c bus, uint8_t address, uint16_t which);
int tca9555_read(hal_i2c bus, uint8_t address, uint16_t *pins);

int mcp23017_write(hal_i2c bus, uint8_t address, uint16_t pins);
/* GPA7 and GPB7 can only be outputs: as inputs they may spoil the bus while they are read, so HAL_ERANGE. They are
 * inputs until this call. */
#define MCP23017_OUTPUTS 0x8080
int mcp23017_inputs(hal_i2c bus, uint8_t address, uint16_t which, uint16_t pull_ups);
/* INTA and INTB, joined and open-drain, go low when one of these inputs changes, until
 * mcp23017_read(). They need a pull-up resistor, and a line of their own: until this call
 * they drive it high, against any other chip that pulls it down. */
int mcp23017_interrupts(hal_i2c bus, uint8_t address, uint16_t which);
int mcp23017_read(hal_i2c bus, uint8_t address, uint16_t *pins);

#endif
