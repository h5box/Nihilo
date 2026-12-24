#include "ina219_drv.h"

enum { CONFIG = 0x00, SHUNT = 0x01, BUS = 0x02 };
enum { RESET = 0x8000, UP_TO_32V = 0x2000, CONTINUOUS_BOTH = 7, AVERAGING = 8 };

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint16_t *value) {
    uint8_t b[2];
    int e = hal_i2c_write_read(bus, address, &reg, 1, b, 2);
    if (!e)
        *value = (uint16_t)(b[0] << 8 | b[1]);
    return e;
}

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint16_t value) {
    const uint8_t b[] = {reg, (uint8_t)(value >> 8), (uint8_t)value};
    return hal_i2c_write(bus, address, b, sizeof b);
}

int ina219_start(hal_i2c bus, uint8_t address, ina219_range range, uint8_t samples) {
    unsigned mean = AVERAGING | (samples < 7 ? samples : 7);
    int e = set(bus, address, CONFIG, RESET);
    if (e) /* a bus that was held since a reset is free now */
        e = set(bus, address, CONFIG, RESET);
    if (e)
        return e;
    return set(bus, address, CONFIG, (uint16_t)(UP_TO_32V | range << 11 | mean << 7 | mean << 3 | CONTINUOUS_BOTH));
}

int ina219_read(hal_i2c bus, uint8_t address, int32_t *bus_millivolts, int32_t *shunt_microvolts) {
    uint16_t shunt, volts;
    int e = get(bus, address, SHUNT, &shunt);
    if (!e)
        e = get(bus, address, BUS, &volts);
    if (e)
        return e;
    *shunt_microvolts = (int32_t)(int16_t)shunt * 10;
    *bus_millivolts = (int32_t)(volts >> 3) * 4;
    return HAL_OK;
}
