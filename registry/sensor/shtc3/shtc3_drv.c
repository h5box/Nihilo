#include "shtc3_drv.h"

enum { SLEEP = 0xb098, WAKE_UP = 0x3517, MEASURE = 0x7866 };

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

/* span * word / 65536, rounded. */
static int32_t scaled(const uint8_t *word, uint32_t span) {
    return (int32_t)((span * (uint32_t)(word[0] << 8 | word[1]) + 32768) >> 16);
}

int shtc3_read(hal_i2c bus, uint8_t address, shtc3_sample *out) {
    uint8_t b[6];
    int e = command(bus, address, WAKE_UP);
    if (e) { /* a bus that was held since a reset is free now */
        /* It measures up to 12.1 ms if it was asked before the processor was reset. */
        hal_sleep_ms(14);
        e = command(bus, address, WAKE_UP);
    }
    if (e)
        return e;
    hal_sleep_ms(2); /* 0.24 ms, and the first of these may be short */
    e = command(bus, address, MEASURE);
    if (e)
        return e;
    hal_sleep_ms(14);
    e = hal_i2c_read(bus, address, b, sizeof b);
    int slept = command(bus, address, SLEEP);
    if (e || slept)
        return e ? e : slept;
    if (checksum(b) != b[2] || checksum(b + 3) != b[5])
        return HAL_EDATA;
    out->centi_celsius = (int16_t)(scaled(b, 17500) - 4500);
    out->centi_percent = (uint16_t)scaled(b + 3, 10000);
    return HAL_OK;
}
