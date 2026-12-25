/* Portable I2C/SMBus driver for Microchip EMC2301 PWM fan controller (DS20006532A). */
#include "emc2301_drv.h"

enum {
    REG_CONFIG = 0x20,
    REG_FAN_STALL = 0x25,
    REG_FAN_INT_EN = 0x29,
    REG_PWM_OUT_CFG = 0x2B,
    REG_FAN1_SETTING = 0x30,
    REG_FAN1_CFG1 = 0x32,
    REG_TACH1_HI = 0x3E,
    REG_TACH1_LO = 0x3F,
    REG_PRODUCT_ID = 0xFD,
    REG_MFR_ID = 0xFE,
    REG_REVISION = 0xFF,
};

static int rd8(hal_i2c bus, uint8_t addr, uint8_t reg, uint8_t *out) {
    return hal_i2c_write_read(bus, addr, &reg, 1, out, 1);
}

static int wr8(hal_i2c bus, uint8_t addr, uint8_t reg, uint8_t val) {
    uint8_t buf[2] = {reg, val};
    return hal_i2c_write(bus, addr, buf, sizeof buf);
}

int emc2301_init(hal_i2c bus, uint8_t address, bool push_pull, bool enable_alert) {
    uint8_t pid = 0u, mid = 0u, rev = 0u;
    int e = rd8(bus, address, REG_PRODUCT_ID, &pid);
    if (!e)
        e = rd8(bus, address, REG_MFR_ID, &mid);
    if (!e)
        e = rd8(bus, address, REG_REVISION, &rev);
    if (e)
        return e;
    if (pid != EMC2301_PRODUCT_ID || mid != EMC2301_MFR_ID || rev != EMC2301_REV_ID)
        return HAL_EDATA;

    /* Clear MASK bit 7 in CONFIG (0x20) when alert is requested; keep DIS_TO bit 6 set. */
    e = wr8(bus, address, REG_CONFIG, enable_alert ? 0x40u : 0xC0u);
    if (!e)
        e = wr8(bus, address, REG_PWM_OUT_CFG, push_pull ? 0x01u : 0x00u);
    if (!e)
        e = wr8(bus, address, REG_FAN_INT_EN, enable_alert ? 0x01u : 0x00u);
    return e;
}

int emc2301_set_duty(hal_i2c bus, uint8_t address, uint8_t duty) {
    return wr8(bus, address, REG_FAN1_SETTING, duty);
}

int emc2301_read_rpm(hal_i2c bus, uint8_t address, uint32_t *rpm) {
    if (!rpm)
        return HAL_ERANGE;
    uint8_t cfg1 = 0u, hi = 0u, lo = 0u;
    int e = rd8(bus, address, REG_FAN1_CFG1, &cfg1);
    /* Sec. 6.22: reading TACH1 High (0x3E) latches TACH1 Low (0x3F) atomically. */
    if (!e)
        e = rd8(bus, address, REG_TACH1_HI, &hi);
    if (!e)
        e = rd8(bus, address, REG_TACH1_LO, &lo);
    if (e)
        return e;

    uint32_t count = ((uint32_t)hi << 5) | ((uint32_t)lo >> 3);
    if (count == 0u || count >= 0x1FE0u) {
        *rpm = 0u;
        return HAL_OK;
    }
    uint32_t mult = 1u << ((cfg1 >> 5) & 0x03u); /* RNG1[1:0] -> m = 1, 2, 4, 8 */
    *rpm = (3932160u * mult) / count;
    return HAL_OK;
}

int emc2301_is_stalled(hal_i2c bus, uint8_t address, bool *stalled) {
    if (!stalled)
        return HAL_ERANGE;
    uint8_t st = 0u;
    int e = rd8(bus, address, REG_FAN_STALL, &st);
    if (!e)
        *stalled = (st & 0x01u) != 0u;
    return e;
}
