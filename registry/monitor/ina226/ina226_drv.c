#include "ina226_drv.h"

enum { CONFIG = 0x00, SHUNT = 0x01, BUS = 0x02, MASK = 0x06, LIMIT = 0x07, MAKER = 0xfe };
enum { RESET = 0x8000, FIXED = 0x4000, CONTINUOUS_BOTH = 7 };
enum { SHUNT_OVER = 0x8000, ALERTED = 0x0010, LATCHED = 0x0001 };
enum { TI = 0x5449 };
enum { NANOVOLTS = 2500 }; /* one step of the shunt register */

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

int ina226_start(hal_i2c bus, uint8_t address, ina226_time time, ina226_mean mean) {
    uint16_t maker;
    int e = get(bus, address, MAKER, &maker);
    if (e) /* a bus that was held since a reset is free now */
        e = get(bus, address, MAKER, &maker);
    if (e)
        return e;
    if (maker != TI)
        return HAL_EDATA;
    e = set(bus, address, CONFIG, RESET);
    if (e)
        return e;
    return set(bus, address, CONFIG, (uint16_t)(FIXED | mean << 9 | time << 6 | time << 3 | CONTINUOUS_BOTH));
}

int ina226_read(hal_i2c bus, uint8_t address, int32_t *bus_millivolts, int32_t *shunt_nanovolts) {
    uint16_t shunt, volts;
    int e = get(bus, address, SHUNT, &shunt);
    if (!e)
        e = get(bus, address, BUS, &volts);
    if (e)
        return e;
    *shunt_nanovolts = (int32_t)(int16_t)shunt * NANOVOLTS;
    *bus_millivolts = (int32_t)volts * 5 / 4;
    return HAL_OK;
}

int ina226_alert_above(hal_i2c bus, uint8_t address, int32_t shunt_nanovolts) {
    int32_t steps = shunt_nanovolts / NANOVOLTS;
    if (steps > INT16_MAX || steps < INT16_MIN)
        return HAL_EDATA;
    int e = set(bus, address, LIMIT, (uint16_t)steps);
    return e ? e : set(bus, address, MASK, SHUNT_OVER | LATCHED);
}

int ina226_alerted(hal_i2c bus, uint8_t address) {
    uint16_t mask;
    int e = get(bus, address, MASK, &mask);
    return e ? e : !!(mask & ALERTED);
}

/* MASK says it, too, but reading that forgets an alert, and whatever ALERT has shut off comes on again. */
int ina226_guards(hal_i2c bus, uint8_t address, int32_t shunt_nanovolts) {
    uint16_t limit;
    int e = get(bus, address, LIMIT, &limit);
    return e ? e : (int16_t)limit == shunt_nanovolts / NANOVOLTS;
}
