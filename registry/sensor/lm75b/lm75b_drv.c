/* Portable I2C driver for NXP LM75B 11-bit temperature sensor & thermal watchdog. */
#include "lm75b_drv.h"

enum {
    REG_TEMP = 0x00,
    REG_CONF = 0x01,
    REG_THYST = 0x02,
    REG_TOS = 0x03,
};

int lm75b_config(hal_i2c bus, uint8_t address, bool shutdown, bool interrupt_mode, bool active_high_os,
                 uint8_t fault_queue) {
    if (fault_queue > 3u)
        return HAL_ERANGE;
    uint8_t conf = (uint8_t)((fault_queue << 3) | (active_high_os ? 0x04u : 0u) | (interrupt_mode ? 0x02u : 0u) |
                             (shutdown ? 0x01u : 0u));
    uint8_t buf[2] = {REG_CONF, conf};
    return hal_i2c_write(bus, address, buf, sizeof buf);
}

static int wr_thresh(hal_i2c bus, uint8_t addr, uint8_t reg, int16_t half_c) {
    uint16_t raw = (uint16_t)((int16_t)(half_c << 7));
    uint8_t buf[3] = {reg, (uint8_t)(raw >> 8), (uint8_t)(raw & 0x80u)};
    return hal_i2c_write(bus, addr, buf, sizeof buf);
}

int lm75b_set_thresholds(hal_i2c bus, uint8_t address, int16_t tos_half_c, int16_t thyst_half_c) {
    int e = wr_thresh(bus, address, REG_TOS, tos_half_c);
    if (!e)
        e = wr_thresh(bus, address, REG_THYST, thyst_half_c);
    return e;
}

int lm75b_read_millicelsius(hal_i2c bus, uint8_t address, int32_t *milli_c) {
    if (!milli_c)
        return HAL_ERANGE;
    uint8_t reg = REG_TEMP;
    uint8_t b[2] = {0};
    int e = hal_i2c_write_read(bus, address, &reg, 1, b, sizeof b);
    if (e)
        return e;
    int16_t raw = (int16_t)((uint16_t)b[0] << 8 | b[1]);
    int32_t eighths = (int32_t)(raw >> 5);
    *milli_c = eighths * 125;
    return HAL_OK;
}
