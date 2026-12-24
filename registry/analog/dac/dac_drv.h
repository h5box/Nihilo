/* Driver for the converters MCP4725 (one output) and MCP4728 (four) on any hal.h. Each function
 * returns 0 or a negative HAL_E* code; HAL_ERANGE for a code above 4095 or an output that is not
 * there. */
#ifndef DAC_DRV_H
#define DAC_DRV_H

#include "hal.h"

/* What the code 4096 would be. */
typedef enum { DAC_SUPPLY, DAC_2V048, DAC_4V096 } dac_scale;

int mcp4725_write(hal_i2c bus, uint8_t address, uint16_t code);
/* The code that it starts with from now on, and gives at once. Returns when it is kept, after 50 ms
 * at most. The EEPROM takes a million writes: for settings, not for signals. */
int mcp4725_keep(hal_i2c bus, uint8_t address, uint16_t code);

/* Output 0 is A. The output follows at once, whatever LDAC is. */
int mcp4728_write(hal_i2c bus, uint8_t address, int output, dac_scale scale, uint16_t code);
/* As mcp4725_keep(), for one output and its scale. */
int mcp4728_keep(hal_i2c bus, uint8_t address, int output, dac_scale scale, uint16_t code);

#endif
