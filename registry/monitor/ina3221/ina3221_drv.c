#include "ina3221_drv.h"

enum { CONFIG = 0x00, SHUNT_1 = 0x01, CRITICAL_1 = 0x07, MASK = 0x0f, UPPER = 0x10, LOWER = 0x11, DIE = 0xff };
enum { RESET = 0x8000, CONTINUOUS_BOTH = 7 };
enum { KEEP_CRITICAL = 0x0400 };
enum { INA3221 = 0x3220 };
enum { MICROVOLTS = 40, MILLIVOLTS = 8 }; /* one step; the lowest three bits of a register are none */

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

static int set_steps(hal_i2c bus, uint8_t address, uint8_t reg, int32_t steps) {
    return steps < -0x1000 || steps > 0xfff ? HAL_EDATA : set(bus, address, reg, (uint16_t)(steps * 8));
}

int ina3221_start(hal_i2c bus, uint8_t address, unsigned channels, ina3221_time time, ina3221_mean mean) {
    uint16_t die;
    if (channels < 1 || channels > 7)
        return HAL_EDATA;
    int e = get(bus, address, DIE, &die);
    if (e) /* a bus that was held since a reset is free now */
        e = get(bus, address, DIE, &die);
    if (e)
        return e;
    if (die != INA3221)
        return HAL_EDATA;
    e = set(bus, address, CONFIG, RESET);
    if (e)
        return e;
    unsigned enabled = (channels & 1) << 14 | (channels & 2) << 12 | (channels & 4) << 10;
    return set(bus, address, CONFIG, (uint16_t)(enabled | mean << 9 | time << 6 | time << 3 | CONTINUOUS_BOTH));
}

int ina3221_read(hal_i2c bus, uint8_t address, unsigned channel, int32_t *bus_millivolts, int32_t *shunt_microvolts) {
    uint16_t shunt, volts;
    if (channel < 1 || channel > 3)
        return HAL_EDATA;
    uint8_t at = (uint8_t)(SHUNT_1 + 2 * (channel - 1));
    int e = get(bus, address, at, &shunt);
    if (!e)
        e = get(bus, address, (uint8_t)(at + 1), &volts);
    if (e)
        return e;
    *shunt_microvolts = (int16_t)shunt / 8 * MICROVOLTS;
    *bus_millivolts = (int16_t)volts / 8 * MILLIVOLTS;
    return HAL_OK;
}

int ina3221_critical_above(hal_i2c bus, uint8_t address, unsigned channel, int32_t shunt_microvolts) {
    if (channel < 1 || channel > 3)
        return HAL_EDATA;
    int e = set_steps(bus, address, (uint8_t)(CRITICAL_1 + 2 * (channel - 1)), shunt_microvolts / MICROVOLTS);
    return e ? e : set(bus, address, MASK, KEEP_CRITICAL);
}

int ina3221_rails_valid(hal_i2c bus, uint8_t address, int32_t good_millivolts, int32_t bad_millivolts) {
    int e = set_steps(bus, address, LOWER, bad_millivolts / MILLIVOLTS);
    return e ? e : set_steps(bus, address, UPPER, good_millivolts / MILLIVOLTS);
}

int ina3221_alerts(hal_i2c bus, uint8_t address) {
    uint16_t mask;
    int e = get(bus, address, MASK, &mask);
    return e ? e : (mask >> 9 & 1) | (mask >> 7 & 2) | (mask >> 5 & 4);
}
