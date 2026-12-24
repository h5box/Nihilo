#include "ina228_drv.h"

enum { CONFIG = 0x00, ADC_CONFIG = 0x01, SHUNT_CAL = 0x02, VSHUNT = 0x04, VBUS = 0x05, DIETEMP = 0x06 };
enum { ENERGY = 0x09, CHARGE = 0x0a, DIAG_ALRT = 0x0b, SOVL = 0x0c, MANUFACTURER_ID = 0x3e };
enum { RESET = 0x8000, CLEAR = 0x4000, FINE_RANGE = 0x10, CONTINUOUS_ALL = 0xf000 };
enum { LATCHED = 0x8000, SHUNT_OVER = 0x40, TI = 0x5449 };

static int get(hal_i2c bus, uint8_t address, uint8_t reg, unsigned bytes, uint64_t *value) {
    uint8_t b[5];
    int e = hal_i2c_write_read(bus, address, &reg, 1, b, bytes);
    if (e)
        return e;
    *value = 0;
    for (unsigned i = 0; i < bytes; i++)
        *value = *value << 8 | b[i];
    return HAL_OK;
}

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint16_t value) {
    const uint8_t b[] = {reg, (uint8_t)(value >> 8), (uint8_t)value};
    return hal_i2c_write(bus, address, b, sizeof b);
}

static uint16_t config(ina228_range range) {
    return range == INA228_41MV ? FINE_RANGE : 0;
}

int ina228_start(hal_i2c bus, uint8_t address, ina228_range range, ina228_time time, ina228_mean mean) {
    uint64_t id;
    int e = get(bus, address, MANUFACTURER_ID, 2, &id);
    if (e) /* a bus that was held since a reset is free now */
        e = get(bus, address, MANUFACTURER_ID, 2, &id);
    if (e)
        return e;
    if (id != TI)
        return HAL_EDATA;
    e = set(bus, address, CONFIG, RESET);
    if (e)
        return e;
    hal_sleep_ms(1); /* 300 us */
    e = set(bus, address, CONFIG, config(range));
    if (e)
        return e;
    return set(bus, address, ADC_CONFIG, (uint16_t)(CONTINUOUS_ALL | time << 9 | time << 6 | time << 3 | mean));
}

int ina228_read(hal_i2c bus, uint8_t address, ina228_range range, int32_t *bus_microvolts, int32_t *shunt_nanovolts) {
    uint64_t shunt, volts;
    int e = get(bus, address, VSHUNT, 3, &shunt);
    if (!e)
        e = get(bus, address, VBUS, 3, &volts);
    if (e)
        return e;
    /* 20 bits above four zeros: 312.5 nV and 195.3125 uV. */
    *shunt_nanovolts = (int32_t)(uint32_t)(shunt << 8) / 4096 * 625 / 2;
    *bus_microvolts = (int32_t)((int64_t)(volts >> 4) * 3125 / 16);
    if (range == INA228_41MV)
        *shunt_nanovolts /= 4;
    return HAL_OK;
}

int ina228_temperature(hal_i2c bus, uint8_t address, int32_t *millidegrees) {
    uint64_t t;
    int e = get(bus, address, DIETEMP, 2, &t);
    if (!e)
        *millidegrees = (int16_t)t * 125 / 16; /* 7.8125 mC */
    return e;
}

int ina228_scale(hal_i2c bus, uint8_t address, ina228_range range, uint32_t step_nanoamps, uint32_t shunt_microohms) {
    /* 13107.2e6 times amperes times ohms. */
    uint64_t product = (uint64_t)step_nanoamps * shunt_microohms;
    if (product > UINT64_C(10000000000))
        return HAL_ERANGE;
    uint64_t scale = (product * (range == INA228_41MV ? 4 : 1) * 8192 + 312500000) / 625000000;
    if (scale == 0 || scale > 0x7fff)
        return HAL_ERANGE;
    return set(bus, address, SHUNT_CAL, (uint16_t)scale);
}

int ina228_read_sums(hal_i2c bus, uint8_t address, int64_t *charge, int64_t *energy) {
    uint64_t c, w;
    int e = get(bus, address, CHARGE, 5, &c);
    if (!e)
        e = get(bus, address, ENERGY, 5, &w);
    if (e)
        return e;
    *charge = (int64_t)(c << 24) / (1 << 24);
    *energy = (int64_t)w;
    return HAL_OK;
}

int ina228_clear_sums(hal_i2c bus, uint8_t address, ina228_range range) {
    return set(bus, address, CONFIG, config(range) | CLEAR);
}

int ina228_alert_above(hal_i2c bus, uint8_t address, ina228_range range, int32_t shunt_microvolts) {
    /* 5 uV, or 1.25 uV. */
    int32_t steps = range == INA228_41MV ? shunt_microvolts * 4 / 5 : shunt_microvolts / 5;
    if (steps > INT16_MAX || steps < INT16_MIN)
        return HAL_ERANGE;
    int e = set(bus, address, SOVL, (uint16_t)steps);
    return e ? e : set(bus, address, DIAG_ALRT, LATCHED);
}

int ina228_alerted(hal_i2c bus, uint8_t address) {
    uint64_t diag;
    int e = get(bus, address, DIAG_ALRT, 2, &diag);
    return e ? e : (diag & SHUNT_OVER) != 0;
}
