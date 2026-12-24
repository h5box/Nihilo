#include "sgp40_drv.h"

enum { MEASURE = 0x260f, HEATER_OFF = 0x3615 };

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

/* A command, a second time if the first is refused: a bus that was held since a reset is free
 * then, and the sensor, busy for up to 30 ms with what it was told before, is ready. */
static int command(hal_i2c bus, uint8_t address, const uint8_t *bytes, int n) {
    int e = hal_i2c_write(bus, address, bytes, n);
    if (e) {
        hal_sleep_ms(34);
        e = hal_i2c_write(bus, address, bytes, n);
    }
    return e;
}

/* part of span, as a word of 16 bits with its checksum. */
static void put(uint8_t *to, int32_t part, int32_t span) {
    part = part < 0 ? 0 : part > span ? span : part;
    uint32_t word = ((uint32_t)part * 65535 + (uint32_t)span / 2) / (uint32_t)span;
    to[0] = (uint8_t)(word >> 8);
    to[1] = (uint8_t)word;
    to[2] = checksum(to);
}

int sgp40_read(hal_i2c bus, uint8_t address, int16_t centi_celsius, uint16_t centi_percent, uint16_t *ticks) {
    uint8_t b[8] = {MEASURE >> 8, MEASURE & 0xff};
    put(b + 2, centi_percent, 10000);
    put(b + 5, centi_celsius + 4500, 17500);
    int e = command(bus, address, b, sizeof b);
    if (e)
        return e;
    hal_sleep_ms(34); /* 30 ms; the first of these may be short, and the clock fast */
    e = hal_i2c_read(bus, address, b, 3);
    if (e)
        return e;
    if (checksum(b) != b[2])
        return HAL_EDATA;
    *ticks = (uint16_t)(b[0] << 8 | b[1]);
    return HAL_OK;
}

int sgp40_off(hal_i2c bus, uint8_t address) {
    static const uint8_t OFF[] = {HEATER_OFF >> 8, HEATER_OFF & 0xff};
    return command(bus, address, OFF, 2);
}
