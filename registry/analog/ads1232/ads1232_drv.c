#include "ads1232_drv.h"

void ads1232_init(ads1232 *d, hal_pin sclk, hal_pin dout, hal_pin pdwn) {
    d->sclk = sclk;
    d->dout = dout;
    d->pdwn = pdwn;
    hal_pin_mode(sclk, HAL_OUT);
    hal_pin_write(sclk, false);
    hal_pin_mode(dout, HAL_IN);
    if (pdwn != HAL_NO_PIN) {
        /* SBAS350H Fig. 7-15 power-up reset pulse (>= 26 us high, >= 26 us low, then high). */
        hal_pin_mode(pdwn, HAL_OUT);
        hal_pin_write(pdwn, false);
        hal_delay_us(20);
        hal_pin_write(pdwn, true);
        hal_delay_us(30);
        hal_pin_write(pdwn, false);
        hal_delay_us(30);
        hal_pin_write(pdwn, true);
    }
}

bool ads1232_ready(const ads1232 *d) {
    return !hal_pin_read(d->dout);
}

int ads1232_read(const ads1232 *d, uint32_t timeout_ms, bool calibrate, int32_t *out) {
    uint32_t start = hal_millis();
    while (!ads1232_ready(d)) {
        if (hal_millis() - start >= timeout_ms)
            return HAL_ETIMEOUT;
        hal_sleep_ms(1);
    }
    uint32_t raw = 0;
    for (int i = 0; i < 24; i++) {
        hal_pin_write(d->sclk, true);
        hal_delay_us(1);
        raw = (raw << 1) | (hal_pin_read(d->dout) ? 1u : 0u);
        hal_pin_write(d->sclk, false);
        hal_delay_us(1);
    }
    /* 25th clock forces DRDY/DOUT high; optional 26th clock starts offset calibration. */
    int extra = calibrate ? 2 : 1;
    for (int i = 0; i < extra; i++) {
        hal_pin_write(d->sclk, true);
        hal_delay_us(1);
        hal_pin_write(d->sclk, false);
        hal_delay_us(1);
    }
    if (raw & 0x800000u)
        raw |= 0xff000000u;
    *out = (int32_t)raw;
    return HAL_OK;
}
