/* Portable I2C driver for Bosch Sensortec BMI323 (BST-BMI323-DS000-13 Rev 1.7, pp. 59-64, 199). */
#include "bmi323_drv.h"

static int write_word16(hal_i2c bus, uint8_t address, uint8_t reg, uint16_t val) {
    const uint8_t out[3] = {reg, (uint8_t)(val & 0xFFu), (uint8_t)(val >> 8)};
    return hal_i2c_write(bus, address, out, sizeof out);
}

static int read_words16(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *raw_with_dummy, size_t n_words) {
    /* Sec. 7.2.2 p. 199: I2C read returns 2 dummy bytes before LSB/MSB data pairs. */
    return hal_i2c_write_read(bus, address, &reg, 1, raw_with_dummy, 2u + 2u * n_words);
}

int bmi323_start(hal_i2c bus, uint8_t address) {
    uint8_t id_buf[4] = {0, 0, 0, 0};
    hal_sleep_ms(2); /* > 1.5 ms POR to serial IF (Table 1 p. 8) */
    int e = read_words16(bus, address, 0x00u, id_buf, 1u);
    if (e != HAL_OK)
        return e;
    /* Bits [15:8] must be ignored per p. 64; low byte [7:0] must be 0x43. */
    if (id_buf[2] != BMI323_CHIP_ID_LOW)
        return HAL_EDATA;

    e = write_word16(bus, address, 0x7Eu, 0xDEAFu); /* Soft reset (Sec. 5.17 p. 59) */
    if (e != HAL_OK)
        return e;
    hal_sleep_ms(3);

    /* ACC_CONF (0x20): HP mode (7), range +/-16 g (3), ODR 200 Hz (9) -> 0x7039. */
    e = write_word16(bus, address, 0x20u, 0x7039u);
    if (e != HAL_OK)
        return e;
    /* GYR_CONF (0x21): HP mode (7), range +/-2000 dps (4), ODR 200 Hz (9) -> 0x7049. */
    e = write_word16(bus, address, 0x21u, 0x7049u);
    if (e != HAL_OK)
        return e;

    hal_sleep_ms(40); /* > 30 ms gyro turn-on + 1 sample period at 200 Hz */
    return HAL_OK;
}

static int16_t word_le(const uint8_t *p) {
    return (int16_t)((uint16_t)p[0] | ((uint16_t)p[1] << 8));
}

int bmi323_read(hal_i2c bus, uint8_t address, imu_sample *out) {
    uint8_t buf[14]; /* 2 dummy bytes + 6 words (ACC X/Y/Z, GYR X/Y/Z) */
    int e = read_words16(bus, address, 0x03u, buf, 6u);
    if (e != HAL_OK)
        return e;
    for (int i = 0; i < 3; i++) {
        int16_t a_raw = word_le(buf + 2 + 2 * i);
        int16_t g_raw = word_le(buf + 8 + 2 * i);
        if (a_raw == (int16_t)-32768 || g_raw == (int16_t)-32768)
            return HAL_EDATA;
        /* +/-16 g: 2048 LSB/g -> mg = raw * 1000 / 2048 = raw * 125 / 256. */
        int32_t a_num = (int32_t)a_raw * 125;
        out->milli_g[i] = (int16_t)((a_num + (a_num < 0 ? -128 : 128)) / 256);
        /* +/-2000 dps: 16.384 LSB/dps -> mdps = raw * 1000000 / 16384 = raw * 15625 / 256. */
        int32_t g_num = (int32_t)g_raw * 15625;
        out->milli_dps[i] = (g_num + (g_num < 0 ? -128 : 128)) / 256;
    }
    return HAL_OK;
}
