/* Driver for the converters MCP3004, MCP3008, MCP3204 and MCP3208 on any hal.h. It moves the four wires itself,
 * so any pins will do. With CS, CLK, DIN and DOUT wired to `mcu.out(adc_cs)`, `mcu.out(adc_clk)`,
 * `mcu.out(adc_din)` and `mcu.in(adc_dout)`:
 *
 *     const mcp3008 adc = {BOARD_ADC_CS, BOARD_ADC_CLK, BOARD_ADC_DIN, BOARD_ADC_DOUT};
 *     mcp3008_init(&adc);
 *     int level = mcp3008_read(&adc, 3);
 */
#ifndef MCP3008_H
#define MCP3008_H

#include "hal.h"

typedef struct {
    hal_pin cs, clk, din, dout;
} mcp3008;

/* Leaves the converter asleep. */
void mcp3008_init(const mcp3008 *adc);

/* Channel 0 to 7 against ground: 0 to 1023, where 1024 would be the voltage at VREF. For another channel
 * HAL_ERANGE. */
int mcp3008_read(const mcp3008 *adc, int channel);

/* Channel 0 against 1, or 2 against 3 and so on; an odd number swaps the two. The negative one has
 * to stay within 0.1 V of ground, and a negative difference reads 0. */
int mcp3008_read_pair(const mcp3008 *adc, int channel);

/* The same of an MCP3204 or MCP3208, which have 12 bits: 0 to 4095. */
int mcp3208_read(const mcp3008 *adc, int channel);
int mcp3208_read_pair(const mcp3008 *adc, int channel);

#endif
