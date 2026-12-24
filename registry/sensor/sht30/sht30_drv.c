#include "sht30_drv.h"

enum { MEASURE = 0x2400 };

static int command(hal_i2c bus, uint8_t address, unsigned code) {
    uint8_t b[2] = {(uint8_t)(code >> 8), (uint8_t)code};
    return hal_i2c_write(bus, address, b, 2);
}

/* CRC-8 with the polynomial 0x31, starting at 0xff. */
static uint8_t checksum(const uint8_t *word) {
    unsigned crc = 0xff;
    for (int i = 0; i < 2; i++) {
        crc ^= word[i];
        for (int bit = 0; bit < 8; bit++)
            crc = crc & 0x80 ? crc << 1 ^ 0x131 : crc << 1;
    }
    return (uint8_t)crc;
}

/* span * word / 65535, rounded; a shift, because a division is a long loop on a
 * small processor. */
static int32_t scaled(const uint8_t *word, uint32_t span) {
    uint32_t x = span * (uint32_t)(word[0] << 8 | word[1]) + 32767;
    return (int32_t)((x + (x >> 16)) >> 16);
}

int sht30_read(hal_i2c bus, uint8_t address, sht30_sample *out) {
    uint8_t b[6];
    int e = command(bus, address, MEASURE);
    if (e) { /* a bus that was held since a reset is free now */
        /* It needs 1.5 ms after power-up, and measures up to 15.5 ms if it was asked
         * before the processor was reset. */
        hal_sleep_ms(17);
        e = command(bus, address, MEASURE);
    }
    if (e)
        return e;
    hal_sleep_ms(17); /* the first of these may be short */
    e = hal_i2c_read(bus, address, b, sizeof b);
    if (e)
        return e;
    if (checksum(b) != b[2] || checksum(b + 3) != b[5])
        return HAL_EDATA;
    out->centi_celsius = (int16_t)(scaled(b, 17500) - 4500);
    out->centi_percent = (uint16_t)scaled(b + 3, 10000);
    return HAL_OK;
}
