#include "vl53l1x_drv.h"

#include "hal.h"

enum {
    REG_EXTSUP = 0x002e,
    REG_GPIO_HV_MUX = 0x0030,
    REG_TIO_HV_STATUS = 0x0031,
    REG_VCSEL_PERIOD_A = 0x0060,
    REG_VCSEL_PERIOD_B = 0x0063,
    REG_INT_CLEAR = 0x0086,
    REG_MODE_START = 0x0087,
    REG_RANGE_STATUS = 0x0089,
    REG_RANGE_MM = 0x0096,
    REG_FW_STATUS = 0x00e5,
    REG_MODEL_ID = 0x010f,
};

static int write_u8(hal_i2c bus, uint16_t reg, uint8_t val) {
    uint8_t buf[3] = {(uint8_t)(reg >> 8), (uint8_t)(reg & 0xffu), val};
    return hal_i2c_write(bus, VL53L1X_ADDR, buf, 3);
}

static int read_buf(hal_i2c bus, uint16_t reg, uint8_t *out, size_t len) {
    uint8_t idx[2] = {(uint8_t)(reg >> 8), (uint8_t)(reg & 0xffu)};
    return hal_i2c_write_read(bus, VL53L1X_ADDR, idx, 2, out, len);
}

int vl53l1x_read_id(hal_i2c bus, uint16_t *sensor_id) {
    uint8_t buf[2] = {0};
    int e = read_buf(bus, REG_MODEL_ID, buf, 2);
    if (e != HAL_OK)
        return e;
    if (sensor_id)
        *sensor_id = (uint16_t)(((uint16_t)buf[0] << 8) | buf[1]);
    return HAL_OK;
}

int vl53l1x_init(hal_i2c bus, bool io_2v8, vl53l1x_distance_mode mode) {
    for (unsigned i = 0; i < 20u; i++) {
        uint8_t st = 0;
        if (read_buf(bus, REG_FW_STATUS, &st, 1) == HAL_OK && (st & 0x01u))
            break;
        hal_sleep_ms(1);
    }
    int e = write_u8(bus, REG_EXTSUP, io_2v8 ? 0x01u : 0x00u);
    if (e != HAL_OK)
        return e;
    e = write_u8(bus, REG_VCSEL_PERIOD_A, mode == VL53L1X_DIST_SHORT ? 0x07u : 0x0bu);
    if (e != HAL_OK)
        return e;
    e = write_u8(bus, REG_VCSEL_PERIOD_B, mode == VL53L1X_DIST_SHORT ? 0x05u : 0x09u);
    if (e != HAL_OK)
        return e;
    e = write_u8(bus, REG_GPIO_HV_MUX, 0x11u);
    if (e != HAL_OK)
        return e;
    return write_u8(bus, REG_INT_CLEAR, 0x01u);
}

int vl53l1x_start(hal_i2c bus) {
    return write_u8(bus, REG_MODE_START, 0x40u);
}

int vl53l1x_stop(hal_i2c bus) {
    return write_u8(bus, REG_MODE_START, 0x00u);
}

int vl53l1x_read_mm(hal_i2c bus, uint16_t *mm, bool *valid) {
    for (unsigned i = 0; i < 100u; i++) {
        uint8_t tio = 1;
        int e = read_buf(bus, REG_TIO_HV_STATUS, &tio, 1);
        if (e != HAL_OK)
            return e;
        if ((tio & 0x01u) == 0u) /* active-low ready */
            break;
        hal_sleep_ms(2);
    }
    uint8_t rstat = 0;
    uint8_t dist[2] = {0};
    int e = read_buf(bus, REG_RANGE_STATUS, &rstat, 1);
    if (e != HAL_OK)
        return e;
    e = read_buf(bus, REG_RANGE_MM, dist, 2);
    if (e != HAL_OK)
        return e;
    e = write_u8(bus, REG_INT_CLEAR, 0x01u);
    if (e != HAL_OK)
        return e;
    if (mm)
        *mm = (uint16_t)(((uint16_t)dist[0] << 8) | dist[1]);
    if (valid)
        *valid = (rstat & 0x1fu) == 0x09u;
    return HAL_OK;
}
