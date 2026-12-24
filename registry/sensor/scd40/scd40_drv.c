#include "scd40_drv.h"

enum { START = 0x21b1, STOP = 0x3f86, READ = 0xec05, IS_READY = 0xe4b8 };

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

/* Asks for `words` words. */
static int ask(hal_i2c bus, uint8_t address, unsigned code, uint8_t *b, int words) {
    int e = command(bus, address, code);
    if (e) /* a bus that was held since a reset is free now */
        e = command(bus, address, code);
    if (e)
        return e;
    hal_sleep_ms(3); /* 1 ms; the first of these may be short, and the clock fast */
    e = hal_i2c_read(bus, address, b, 3 * words);
    for (int i = 0; i < words && !e; i++)
        if (checksum(b + 3 * i) != b[3 * i + 2])
            e = HAL_EDATA;
    return e;
}

int scd40_start(hal_i2c bus, uint8_t address) {
    int e = command(bus, address, STOP);
    if (e) {
        /* It needs 30 ms after power-up, and half a second if it is just stopping. */
        hal_sleep_ms(530);
        e = command(bus, address, STOP);
    }
    if (e)
        return e;
    hal_sleep_ms(530);
    return command(bus, address, START);
}

int scd40_read(hal_i2c bus, uint8_t address, scd40_sample *out) {
    uint8_t b[9];
    int e = ask(bus, address, IS_READY, b, 1);
    if (e)
        return e;
    if (!((b[0] & 7) | b[1]))
        return SCD40_WAIT;
    e = ask(bus, address, READ, b, 3);
    if (e)
        return e;
    out->ppm = (uint16_t)(b[0] << 8 | b[1]);
    out->centi_celsius = (int16_t)(scaled(b + 3, 17500) - 4500);
    out->centi_percent = (uint16_t)scaled(b + 6, 10000);
    return HAL_OK;
}
