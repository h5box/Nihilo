#include "sht40_drv.h"

enum { MEASURE = 0xfd, RESET = 0x94 };

static int command(hal_i2c bus, uint8_t address, uint8_t code) {
    return hal_i2c_write(bus, address, &code, 1);
}

/* CRC-8 with the polynomial 0x31, starting at 0xff. */
static bool is_intact(const uint8_t *word) {
    unsigned crc = 0xff;
    for (int i = 0; i < 2; i++) {
        crc ^= word[i];
        for (int bit = 0; bit < 8; bit++)
            crc = crc & 0x80 ? crc << 1 ^ 0x131 : crc << 1;
    }
    return crc == word[2];
}

/* span * word / 65535, rounded. Shifting by 16 bits divides by 65536, and the
 * inner shift makes up for that: a division is a long loop on a small processor.
 * It is exact for every word with the two spans below. */
static int32_t scaled(const uint8_t *word, uint32_t span) {
    uint32_t x = span * (uint32_t)(word[0] << 8 | word[1]) + 32767;
    return (int32_t)((x + (x >> 16)) >> 16);
}

int sht40_read(hal_i2c bus, uint8_t address, sht40_sample *out) {
    uint8_t b[6];
    int e = command(bus, address, MEASURE);
    if (e) /* a bus that was held since a reset is free now */
        e = command(bus, address, MEASURE);
    if (e == HAL_ENACK) {
        /* It needs 1 ms after power-up. Or it is still busy with a command from
         * before the processor was reset, which can take a second. */
        command(bus, address, RESET);
        hal_sleep_ms(2);
        e = command(bus, address, MEASURE);
    }
    if (e)
        return e;
    hal_sleep_ms(10); /* it takes up to 8.3 ms, and the first of these may be short */
    e = hal_i2c_read(bus, address, b, sizeof b);
    if (e)
        return e;
    if (!is_intact(b) || !is_intact(b + 3))
        return HAL_EDATA;
    int32_t percent = scaled(b + 3, 12500) - 600; /* may lie a little outside */
    out->centi_celsius = (int16_t)(scaled(b, 17500) - 4500);
    out->centi_percent = (uint16_t)(percent < 0 ? 0 : percent > 10000 ? 10000 : percent);
    return HAL_OK;
}
