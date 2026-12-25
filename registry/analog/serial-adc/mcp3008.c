#include "mcp3008.h"

void mcp3008_init(const mcp3008 *adc) {
    hal_pin_write(adc->cs, true);
    hal_pin_write(adc->clk, false);
    hal_pin_write(adc->din, false);
    hal_pin_mode(adc->cs, HAL_OUT);
    hal_pin_mode(adc->clk, HAL_OUT);
    hal_pin_mode(adc->din, HAL_OUT);
    hal_pin_mode(adc->dout, HAL_IN);
    hal_delay_us(1);
}

/* One pulse of the clock; returns what DOUT was before it fell. At 2.7 V the clock may be high
 * for 370 ns at least, 500 ns for 12 bits, and a bit comes 200 ns after it has fallen: 1 us is enough for both. */
static bool clock(const mcp3008 *adc, bool in) {
    hal_pin_write(adc->din, in);
    hal_delay_us(1);
    hal_pin_write(adc->clk, true);
    hal_delay_us(1);
    bool out = hal_pin_read(adc->dout);
    hal_pin_write(adc->clk, false);
    return out;
}

static int transfer(const mcp3008 *adc, int bits, bool single, int channel) {
    if (channel < 0 || channel > 7)
        return HAL_ERANGE;
    int command = 1 << 4 | (int)single << 3 | channel, result = 0;
    hal_pin_write(adc->cs, false);
    for (int bit = 4; bit >= 0; bit--)
        clock(adc, command >> bit & 1);
    clock(adc, false); /* the input is sampled */
    clock(adc, false); /* the bit that is always low */
    for (int bit = 0; bit < bits; bit++)
        result = result << 1 | (int)clock(adc, false);
    hal_pin_write(adc->cs, true);
    hal_delay_us(1);
    return result;
}

int mcp3008_read(const mcp3008 *adc, int channel) {
    return transfer(adc, 10, true, channel);
}

int mcp3008_read_pair(const mcp3008 *adc, int channel) {
    return transfer(adc, 10, false, channel);
}

int mcp3208_read(const mcp3008 *adc, int channel) {
    return transfer(adc, 12, true, channel);
}

int mcp3208_read_pair(const mcp3008 *adc, int channel) {
    return transfer(adc, 12, false, channel);
}
