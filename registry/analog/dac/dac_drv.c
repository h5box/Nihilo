#include "dac_drv.h"

enum { READY = 0x80, KEEP_25 = 0x60, MULTI = 0x40, SINGLE_KEPT = 0x58 };

/* The first byte that it gives says whether the EEPROM is written. */
static int finished(hal_i2c bus, uint8_t address) {
    for (int ms = 0; ms < 60; ms += 5) {
        uint8_t in;
        hal_sleep_ms(5);
        int e = hal_i2c_read(bus, address, &in, 1);
        if (e)
            return e;
        if (in & READY)
            return 0;
    }
    return HAL_ETIMEOUT;
}

int mcp4725_write(hal_i2c bus, uint8_t address, uint16_t code) {
    uint8_t out[2] = {(uint8_t)(code >> 8), (uint8_t)code};
    return code > 4095 ? HAL_ERANGE : hal_i2c_write(bus, address, out, sizeof out);
}

int mcp4725_keep(hal_i2c bus, uint8_t address, uint16_t code) {
    uint8_t out[3] = {KEEP_25, (uint8_t)(code >> 4), (uint8_t)(code << 4)};
    if (code > 4095)
        return HAL_ERANGE;
    int e = hal_i2c_write(bus, address, out, sizeof out);
    return e ? e : finished(bus, address);
}

static int one(hal_i2c bus, uint8_t address, uint8_t command, int output, dac_scale scale, uint16_t code) {
    static const uint8_t SCALES[3] = {0x00, 0x80, 0x90};
    uint8_t out[3] = {(uint8_t)(command | output << 1), (uint8_t)(SCALES[scale] | code >> 8), (uint8_t)code};
    return code > 4095 || output < 0 || output > 3 ? HAL_ERANGE : hal_i2c_write(bus, address, out, sizeof out);
}

int mcp4728_write(hal_i2c bus, uint8_t address, int output, dac_scale scale, uint16_t code) {
    return one(bus, address, MULTI, output, scale, code);
}

int mcp4728_keep(hal_i2c bus, uint8_t address, int output, dac_scale scale, uint16_t code) {
    int e = one(bus, address, SINGLE_KEPT, output, scale, code);
    return e ? e : finished(bus, address);
}
