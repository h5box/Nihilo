/* Portable I2C driver for TE Connectivity MS5837-30BA (TE datasheet 2019, pp. 7-12). */
#include "ms5837_drv.h"

/* Datasheet p. 2 max conversion times rounded up to integer milliseconds (+1 ms margin). */
static const uint8_t OSR_WAIT_MS[6] = {1, 2, 3, 5, 10, 19};

static uint8_t ms5837_crc4(const uint16_t words[7]) {
    uint16_t n_prom[8];
    for (int i = 0; i < 7; i++)
        n_prom[i] = words[i];
    n_prom[0] &= 0x0FFFu;
    n_prom[7] = 0u;
    uint16_t n_rem = 0u;
    for (int cnt = 0; cnt < 16; cnt++) {
        if (cnt & 1)
            n_rem ^= (uint16_t)(n_prom[cnt >> 1] & 0x00FFu);
        else
            n_rem ^= (uint16_t)(n_prom[cnt >> 1] >> 8);
        for (int n_bit = 8; n_bit > 0; n_bit--) {
            if (n_rem & 0x8000u)
                n_rem = (uint16_t)((n_rem << 1) ^ 0x3000u);
            else
                n_rem = (uint16_t)(n_rem << 1);
        }
    }
    return (uint8_t)((n_rem >> 12) & 0x000Fu);
}

static int read_adc24(hal_i2c bus, uint8_t conv_cmd, uint8_t wait_ms, uint32_t *out) {
    int r = hal_i2c_write(bus, MS5837_ADDR, &conv_cmd, 1);
    if (r != HAL_OK)
        return r;
    hal_sleep_ms(wait_ms);
    uint8_t read_cmd = 0x00u;
    r = hal_i2c_write(bus, MS5837_ADDR, &read_cmd, 1);
    if (r != HAL_OK)
        return r;
    uint8_t buf[3] = {0, 0, 0};
    r = hal_i2c_read(bus, MS5837_ADDR, buf, 3);
    if (r != HAL_OK)
        return r;
    *out = ((uint32_t)buf[0] << 16) | ((uint32_t)buf[1] << 8) | (uint32_t)buf[2];
    return HAL_OK;
}

int ms5837_init(hal_i2c bus, ms5837_cal *cal) {
    uint8_t rst = 0x1Eu;
    int r = hal_i2c_write(bus, MS5837_ADDR, &rst, 1);
    if (r != HAL_OK)
        return r;
    hal_sleep_ms(4);

    for (uint8_t i = 0; i < 7u; i++) {
        uint8_t cmd = (uint8_t)(0xA0u + (i << 1));
        uint8_t buf[2] = {0, 0};
        r = hal_i2c_write(bus, MS5837_ADDR, &cmd, 1);
        if (r != HAL_OK)
            return r;
        r = hal_i2c_read(bus, MS5837_ADDR, buf, 2);
        if (r != HAL_OK)
            return r;
        cal->c[i] = (uint16_t)(((uint16_t)buf[0] << 8) | buf[1]);
    }

    uint8_t expected = (uint8_t)((cal->c[0] >> 12) & 0x0Fu);
    if (ms5837_crc4(cal->c) != expected)
        return HAL_EDATA;
    return HAL_OK;
}

int ms5837_read(hal_i2c bus, const ms5837_cal *cal, ms5837_osr osr, int32_t *pressure_pa, int32_t *temp_c_x100) {
    if ((unsigned)osr > (unsigned)MS5837_OSR_8192)
        return HAL_EDATA;
    uint32_t d1 = 0, d2 = 0;
    uint8_t wait_ms = OSR_WAIT_MS[(unsigned)osr];
    int r = read_adc24(bus, (uint8_t)(0x40u + ((unsigned)osr << 1)), wait_ms, &d1);
    if (r != HAL_OK)
        return r;
    r = read_adc24(bus, (uint8_t)(0x50u + ((unsigned)osr << 1)), wait_ms, &d2);
    if (r != HAL_OK)
        return r;

    int64_t dT = (int64_t)d2 - (int64_t)cal->c[5] * 256;
    int64_t temp = 2000 + (dT * (int64_t)cal->c[6]) / 8388608;
    int64_t off = (int64_t)cal->c[2] * 65536 + ((int64_t)cal->c[4] * dT) / 128;
    int64_t sens = (int64_t)cal->c[1] * 32768 + ((int64_t)cal->c[3] * dT) / 256;

    int64_t ti = 0, offi = 0, sensi = 0;
    if (temp < 2000) {
        int64_t diff = temp - 2000;
        ti = (3 * dT * dT) / 8589934592LL;
        offi = (3 * diff * diff) / 2;
        sensi = (5 * diff * diff) / 8;
        if (temp < -1500) {
            int64_t diff2 = temp + 1500;
            offi += 7 * diff2 * diff2;
            sensi += 4 * diff2 * diff2;
        }
    } else {
        int64_t diff = temp - 2000;
        ti = (2 * dT * dT) / 137438953472LL;
        offi = (diff * diff) / 16;
        sensi = 0;
    }

    int64_t off2 = off - offi;
    int64_t sens2 = sens - sensi;
    int64_t temp2 = temp - ti;
    int64_t p_tenths_mbar = ((((int64_t)d1 * sens2) / 2097152) - off2) / 8192;

    if (temp_c_x100)
        *temp_c_x100 = (int32_t)temp2;
    if (pressure_pa)
        *pressure_pa = (int32_t)(p_tenths_mbar * 10);
    return HAL_OK;
}
