/* Driver for the MCP3421 on any hal.h: one conversion at a time, asleep in between. */
#ifndef MCP3421_DRV_H
#define MCP3421_DRV_H

#include "hal.h"

/* 240, 60, 15 and 3.75 conversions per second. */
typedef enum { MCP3421_12BIT, MCP3421_14BIT, MCP3421_16BIT, MCP3421_18BIT } mcp3421_bits;
/* Up to 2.048 V, 1.024 V, 0.512 V and 0.256 V either way. */
typedef enum { MCP3421_X1, MCP3421_X2, MCP3421_X4, MCP3421_X8 } mcp3421_gain;

/* Starts a conversion, sleeps until it is done and gives nanovolts, at the end of the range what is
 * nearest. Returns 0 or a negative HAL_E* code; HAL_ETIMEOUT if it does not come to an end. */
int mcp3421_read(hal_i2c bus, uint8_t address, mcp3421_bits bits, mcp3421_gain gain, int32_t *nanovolts);

#endif
