#include "mt6825_drv.h"

static bool parity_odd8(uint8_t x) {
    x ^= x >> 4;
    x ^= x >> 2;
    return ((x ^ (x >> 1)) & 1u) != 0;
}

int mt6825_init(hal_spi bus, hal_pin cs, uint32_t hertz) {
    hal_pin_mode(cs, HAL_OUT);
    hal_pin_write(cs, true);
    int e = hal_spi_init(bus, hertz, 3);
    if (e)
        return e;
    hal_spi_gap(bus, 150);
    hal_sleep_ms(MT6825_START_MS);
    return HAL_OK;
}

int mt6825_read(hal_spi bus, hal_pin cs, mt6825_sample *out) {
    const uint8_t tx[4] = {0x83, 0x00, 0x00, 0x00};
    uint8_t rx[4] = {0, 0, 0, 0};
    hal_spi_exchange(bus, cs, tx, rx, 4);
    uint8_t b3 = rx[1], b4 = rx[2], b5 = rx[3];
    /* PC1 (b4 bit 0) enforces even parity across b3[7:0] and b4[7:1]; PC2 (b5 bit 2) across b5[7:3]. */
    if (parity_odd8(b3) != parity_odd8(b4))
        return HAL_EDATA;
    if (parity_odd8((uint8_t)(b5 & 0xfcu)))
        return HAL_EDATA;
    out->angle = ((uint32_t)b3 << 10) | ((uint32_t)(b4 >> 2) << 4) | (uint32_t)(b5 >> 4);
    out->status = (uint8_t)(((b4 & 0x02u) ? MT6825_STATUS_NO_MAG : 0u) | ((b5 & 0x08u) ? MT6825_STATUS_OVERSPEED : 0u));
    return HAL_OK;
}
