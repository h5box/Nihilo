#include "ads124s08_drv.h"

static void send_cmd(const ads124s08 *d, uint8_t cmd) {
    hal_spi_exchange(d->bus, d->cs, &cmd, NULL, 1);
}

int ads124s08_init(const ads124s08 *d, uint32_t hertz) {
    hal_pin_mode(d->cs, HAL_OUT);
    hal_pin_write(d->cs, true);
    hal_pin_mode(d->drdy, HAL_IN);
    int e = hal_spi_init(d->bus, hertz, 1);
    if (e)
        return e;
    hal_spi_gap(d->bus, 100);
    send_cmd(d, 0x06); /* RESET */
    hal_sleep_ms(2);   /* >= 4096 * tCLK = 1.0 ms */
    uint8_t id = 0xff;
    e = ads124s08_read_reg(d, ADS124S08_REG_ID, &id);
    if (e)
        return e;
    if ((id & 0x07u) != 0x00u)
        return HAL_EDATA;
    return ads124s08_write_reg(d, ADS124S08_REG_STATUS, 0x00);
}

int ads124s08_read_reg(const ads124s08 *d, uint8_t reg, uint8_t *out) {
    if (reg > 0x11)
        return HAL_ERANGE;
    const uint8_t tx[3] = {(uint8_t)(0x20u | reg), 0x00, 0x00};
    uint8_t rx[3] = {0, 0, 0};
    hal_spi_exchange(d->bus, d->cs, tx, rx, 3);
    *out = rx[2];
    return HAL_OK;
}

int ads124s08_write_reg(const ads124s08 *d, uint8_t reg, uint8_t value) {
    if (reg > 0x11)
        return HAL_ERANGE;
    const uint8_t tx[3] = {(uint8_t)(0x40u | reg), 0x00, value};
    hal_spi_exchange(d->bus, d->cs, tx, NULL, 3);
    return HAL_OK;
}

void ads124s08_start(const ads124s08 *d) {
    send_cmd(d, 0x08);
}

void ads124s08_stop(const ads124s08 *d) {
    send_cmd(d, 0x0a);
}

int ads124s08_set_mux(const ads124s08 *d, uint8_t muxp, uint8_t muxn) {
    return ads124s08_write_reg(d, ADS124S08_REG_INPMUX, (uint8_t)(((muxp & 0x0fu) << 4) | (muxn & 0x0fu)));
}

int ads124s08_set_pga(const ads124s08 *d, bool enable, uint8_t gain_code) {
    uint8_t v = (uint8_t)((enable ? ADS124S08_PGA_ENABLE : ADS124S08_PGA_BYPASS) | (gain_code & 0x07u));
    return ads124s08_write_reg(d, ADS124S08_REG_PGA, v);
}

int ads124s08_set_idac(const ads124s08 *d, uint8_t mag_code, uint8_t i1_mux, uint8_t i2_mux) {
    int e = ads124s08_write_reg(d, ADS124S08_REG_IDACMAG, mag_code & 0x0fu);
    if (e)
        return e;
    return ads124s08_write_reg(d, ADS124S08_REG_IDACMUX, (uint8_t)(((i2_mux & 0x0fu) << 4) | (i1_mux & 0x0fu)));
}

int ads124s08_read_data(const ads124s08 *d, uint32_t timeout_ms, int32_t *out) {
    uint32_t start = hal_millis();
    while (hal_pin_read(d->drdy)) {
        if (hal_millis() - start >= timeout_ms)
            return HAL_ETIMEOUT;
        hal_sleep_ms(1);
    }
    const uint8_t tx[4] = {0x12, 0x00, 0x00, 0x00};
    uint8_t rx[4] = {0, 0, 0, 0};
    hal_spi_exchange(d->bus, d->cs, tx, rx, 4);
    uint32_t raw = ((uint32_t)rx[1] << 16) | ((uint32_t)rx[2] << 8) | (uint32_t)rx[3];
    if (raw & 0x800000u)
        raw |= 0xff000000u;
    *out = (int32_t)raw;
    return HAL_OK;
}
