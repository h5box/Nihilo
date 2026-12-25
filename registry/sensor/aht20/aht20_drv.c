#include "aht20_drv.h"

enum { BUSY = 0x80, CALIBRATED = 0x08 };

static uint8_t checksum(const uint8_t *b, int n) {
    unsigned crc = 0xff;
    for (int i = 0; i < n; i++) {
        crc ^= b[i];
        for (int bit = 0; bit < 8; bit++)
            crc = crc & 0x80 ? crc << 1 ^ 0x131 : crc << 1;
    }
    return (uint8_t)crc;
}

/* span * word / 2^20, rounded, for words of 20 bits: in two halves, to stay in 32 bits. */
static int32_t scaled(uint32_t word, uint32_t span) {
    return (int32_t)(((word >> 10) * span + (((word & 0x3ff) * span) >> 10) + 512) >> 10);
}

int aht20_read(hal_i2c bus, uint8_t address, aht20_sample *out) {
    static const uint8_t MEASURE[] = {0xac, 0x33, 0x00};
    uint8_t b[7];
    int e = hal_i2c_write(bus, address, MEASURE, sizeof MEASURE);
    if (e) {             /* a bus that was held since a reset is free now */
        hal_sleep_ms(7); /* it listens 5 ms after its supply came */
        e = hal_i2c_write(bus, address, MEASURE, sizeof MEASURE);
    }
    if (e)
        return e;
    hal_sleep_ms(86); /* 80 ms; the first of these may be short, and the clock fast */
    e = hal_i2c_read(bus, address, b, sizeof b);
    if (e)
        return e;
    if (checksum(b, 6) != b[6] || (b[0] & (BUSY | CALIBRATED)) != CALIBRATED)
        return HAL_EDATA;
    uint32_t rh = (uint32_t)b[1] << 12 | (uint32_t)b[2] << 4 | b[3] >> 4;
    uint32_t t = (uint32_t)(b[3] & 15) << 16 | (uint32_t)b[4] << 8 | b[5];
    out->centi_celsius = (int16_t)(scaled(t, 20000) - 5000);
    out->centi_percent = (uint16_t)scaled(rh, 10000);
    return HAL_OK;
}
