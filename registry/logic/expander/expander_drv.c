#include "expander_drv.h"

/* The first of two registers that follow each other, one for each half. */
static int put(hal_i2c bus, uint8_t address, uint8_t first, uint16_t value) {
    uint8_t out[3] = {first, (uint8_t)value, (uint8_t)(value >> 8)};
    return hal_i2c_write(bus, address, out, sizeof out);
}

static int get(hal_i2c bus, uint8_t address, uint8_t first, uint16_t *value) {
    uint8_t in[2];
    int e = hal_i2c_write_read(bus, address, &first, 1, in, 2);
    if (!e)
        *value = (uint16_t)(in[0] | in[1] << 8);
    return e;
}

int pcf8574_write(hal_i2c bus, uint8_t address, uint8_t pins) {
    return hal_i2c_write(bus, address, &pins, 1);
}

int pcf8574_read(hal_i2c bus, uint8_t address, uint8_t *pins) {
    return hal_i2c_read(bus, address, pins, 1);
}

int tca9555_write(hal_i2c bus, uint8_t address, uint16_t pins) {
    return put(bus, address, 0x02, pins);
}

int tca9555_inputs(hal_i2c bus, uint8_t address, uint16_t which) {
    return put(bus, address, 0x06, which);
}

int tca9555_read(hal_i2c bus, uint8_t address, uint16_t *pins) {
    return get(bus, address, 0x00, pins);
}

int mcp23017_write(hal_i2c bus, uint8_t address, uint16_t pins) {
    return put(bus, address, 0x14, pins);
}

int mcp23017_inputs(hal_i2c bus, uint8_t address, uint16_t which, uint16_t pull_ups) {
    if (which & MCP23017_OUTPUTS)
        return HAL_ERANGE;
    int e = put(bus, address, 0x0c, pull_ups);
    return e ? e : put(bus, address, 0x00, which);
}

int mcp23017_interrupts(hal_i2c bus, uint8_t address, uint16_t which) {
    static const uint8_t joined[2] = {0x0a, 0x40 | 0x04};
    int e = hal_i2c_write(bus, address, joined, sizeof joined);
    if (!e)
        e = put(bus, address, 0x08, 0); /* any change counts */
    return e ? e : put(bus, address, 0x04, which);
}

int mcp23017_read(hal_i2c bus, uint8_t address, uint16_t *pins) {
    return get(bus, address, 0x12, pins);
}
