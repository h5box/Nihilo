/* Portable I2C driver for Vishay VCNL4040 (Doc. 84274 Rev. 2.0, pp. 8-12). */
#include "vcnl4040_drv.h"

int vcnl4040_read_word(hal_i2c bus, uint8_t cmd, uint16_t *out) {
    uint8_t buf[2] = {0, 0};
    int r = hal_i2c_write_read(bus, VCNL4040_ADDR, &cmd, 1, buf, 2);
    if (r != HAL_OK)
        return r;
    *out = (uint16_t)buf[0] | ((uint16_t)buf[1] << 8);
    return HAL_OK;
}

int vcnl4040_write_word(hal_i2c bus, uint8_t cmd, uint16_t val) {
    uint8_t buf[3] = {cmd, (uint8_t)(val & 0xFFu), (uint8_t)((val >> 8) & 0xFFu)};
    return hal_i2c_write(bus, VCNL4040_ADDR, buf, 3);
}

int vcnl4040_init(hal_i2c bus) {
    uint16_t id = 0;
    int r = vcnl4040_read_word(bus, VCNL4040_CMD_ID, &id);
    if (r != HAL_OK)
        return r;
    if (id != VCNL4040_DEVICE_ID)
        return HAL_EDATA;

    /* ALS_CONF: ALS_IT=00 (80 ms, 0.1 lx/step), ALS_SD=0 (power on). */
    r = vcnl4040_write_word(bus, VCNL4040_CMD_ALS_CONF, 0x0000u);
    if (r != HAL_OK)
        return r;

    /* PS_CONF3/MS: LED_I=111 (200 mA), normal interrupt mode, white channel enabled. */
    r = vcnl4040_write_word(bus, VCNL4040_CMD_PS_CONF3MS, 0x0700u);
    if (r != HAL_OK)
        return r;

    /* PS_CONF1/2: PS_Duty=1/40, PS_IT=1T, PS_SD=0 (power on), 12-bit output, PS_INT=disabled until configured. */
    return vcnl4040_write_word(bus, VCNL4040_CMD_PS_CONF12, 0x0000u);
}

int vcnl4040_read_ps(hal_i2c bus, uint16_t *counts) {
    return vcnl4040_read_word(bus, VCNL4040_CMD_PS_DATA, counts);
}

int vcnl4040_read_als(hal_i2c bus, uint16_t *counts) {
    return vcnl4040_read_word(bus, VCNL4040_CMD_ALS_DATA, counts);
}

int vcnl4040_read_int_flags(hal_i2c bus, uint8_t *flags) {
    uint16_t word = 0;
    int r = vcnl4040_read_word(bus, VCNL4040_CMD_INT_FLAG, &word);
    if (r != HAL_OK)
        return r;
    *flags = (uint8_t)((word >> 8) & 0xFFu);
    return HAL_OK;
}
