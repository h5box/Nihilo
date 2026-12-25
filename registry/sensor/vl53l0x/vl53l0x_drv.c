#include "vl53l0x_drv.h"

#include "hal.h"

enum {
    REG_SYSRANGE_START = 0x00,
    REG_INT_CFG_GPIO = 0x0a,
    REG_INT_CLEAR = 0x0b,
    REG_INT_STATUS = 0x13,
    REG_RANGE_STATUS = 0x14,
    REG_RANGE_MM = 0x1e,
    REG_GPIO_HV_MUX = 0x84,
    REG_VHV_EXTSUP = 0x89,
    REG_MODEL_ID = 0xc0,
    REG_MODULE_TYPE = 0xc1,
};

static int write_reg8(hal_i2c bus, uint8_t reg, uint8_t val) {
    uint8_t buf[2] = {reg, val};
    return hal_i2c_write(bus, VL53L0X_ADDR, buf, 2);
}

static int read_reg(hal_i2c bus, uint8_t reg, uint8_t *out, size_t len) {
    return hal_i2c_write_read(bus, VL53L0X_ADDR, &reg, 1, out, len);
}

int vl53l0x_read_id(hal_i2c bus, uint8_t *model_id, uint8_t *module_type) {
    uint8_t buf[2] = {0};
    int e = read_reg(bus, REG_MODEL_ID, buf, 2);
    if (e != HAL_OK)
        return e;
    if (model_id)
        *model_id = buf[0];
    if (module_type)
        *module_type = buf[1];
    return HAL_OK;
}

int vl53l0x_init(hal_i2c bus, bool io_2v8) {
    int e = write_reg8(bus, REG_VHV_EXTSUP, io_2v8 ? 0x01u : 0x00u);
    if (e != HAL_OK)
        return e;
    e = write_reg8(bus, REG_INT_CFG_GPIO, 0x04u);
    if (e != HAL_OK)
        return e;
    e = write_reg8(bus, REG_GPIO_HV_MUX, 0x11u);
    if (e != HAL_OK)
        return e;
    return write_reg8(bus, REG_INT_CLEAR, 0x01u);
}

int vl53l0x_measure_mm(hal_i2c bus, uint16_t *mm, bool *valid) {
    int e = write_reg8(bus, REG_INT_CLEAR, 0x01u);
    if (e != HAL_OK)
        return e;
    e = write_reg8(bus, REG_SYSRANGE_START, 0x01u);
    if (e != HAL_OK)
        return e;

    for (unsigned i = 0; i < 100u; i++) {
        uint8_t istat = 0;
        e = read_reg(bus, REG_INT_STATUS, &istat, 1);
        if (e != HAL_OK)
            return e;
        if ((istat & 0x07u) != 0)
            break;
        hal_sleep_ms(2);
    }

    uint8_t rstat = 0;
    uint8_t dist[2] = {0};
    e = read_reg(bus, REG_RANGE_STATUS, &rstat, 1);
    if (e != HAL_OK)
        return e;
    e = read_reg(bus, REG_RANGE_MM, dist, 2);
    if (e != HAL_OK)
        return e;
    (void)write_reg8(bus, REG_INT_CLEAR, 0x01u);

    if (mm)
        *mm = (uint16_t)(((uint16_t)dist[0] << 8) | dist[1]);
    if (valid)
        *valid = ((rstat >> 3) & 0x0fu) == 11u;
    return HAL_OK;
}
