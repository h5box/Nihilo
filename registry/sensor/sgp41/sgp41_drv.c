/* Portable I2C driver for Sensirion SGP41 VOC + NOx gas sensor. */
#include "sgp41_drv.h"

enum {
    CMD_CONDITIONING = 0x2612,
    CMD_MEASURE_RAW = 0x2619,
    CMD_HEATER_OFF = 0x3615,
};

static uint8_t crc8(const uint8_t *word) {
    unsigned crc = 0xFFu;
    for (int i = 0; i < 2; i++) {
        crc ^= word[i];
        for (int b = 0; b < 8; b++)
            crc = (crc & 0x80u) ? ((crc << 1) ^ 0x131u) : (crc << 1);
    }
    return (uint8_t)crc;
}

static void put_comp(uint8_t *to, int32_t part, int32_t span) {
    if (part < 0)
        part = 0;
    if (part > span)
        part = span;
    uint32_t w = ((uint32_t)part * 65535u + (uint32_t)span / 2u) / (uint32_t)span;
    to[0] = (uint8_t)(w >> 8);
    to[1] = (uint8_t)w;
    to[2] = crc8(to);
}

static int send_cmd(hal_i2c bus, uint8_t addr, const uint8_t *buf, size_t n) {
    int e = hal_i2c_write(bus, addr, buf, n);
    if (e) {
        hal_sleep_ms(55);
        e = hal_i2c_write(bus, addr, buf, n);
    }
    return e;
}

int sgp41_conditioning(hal_i2c bus, uint8_t address, int16_t centi_celsius, uint16_t centi_percent,
                       uint16_t *sraw_voc) {
    if (!sraw_voc)
        return HAL_ERANGE;
    uint8_t tx[8] = {CMD_CONDITIONING >> 8, CMD_CONDITIONING & 0xFFu};
    put_comp(tx + 2, centi_percent, 10000);
    put_comp(tx + 5, (int32_t)centi_celsius + 4500, 17500);
    int e = send_cmd(bus, address, tx, sizeof tx);
    if (e)
        return e;
    hal_sleep_ms(55); /* 50 ms max execution time (Table 8 p. 13) */
    uint8_t rx[3] = {0};
    e = hal_i2c_read(bus, address, rx, sizeof rx);
    if (e)
        return e;
    if (crc8(rx) != rx[2])
        return HAL_EDATA;
    *sraw_voc = (uint16_t)((uint16_t)rx[0] << 8 | rx[1]);
    return HAL_OK;
}

int sgp41_measure_raw(hal_i2c bus, uint8_t address, int16_t centi_celsius, uint16_t centi_percent, uint16_t *sraw_voc,
                      uint16_t *sraw_nox) {
    if (!sraw_voc || !sraw_nox)
        return HAL_ERANGE;
    uint8_t tx[8] = {CMD_MEASURE_RAW >> 8, CMD_MEASURE_RAW & 0xFFu};
    put_comp(tx + 2, centi_percent, 10000);
    put_comp(tx + 5, (int32_t)centi_celsius + 4500, 17500);
    int e = send_cmd(bus, address, tx, sizeof tx);
    if (e)
        return e;
    hal_sleep_ms(55); /* 50 ms max execution time (Table 8 p. 13) */
    uint8_t rx[6] = {0};
    e = hal_i2c_read(bus, address, rx, sizeof rx);
    if (e)
        return e;
    if (crc8(rx) != rx[2] || crc8(rx + 3) != rx[5])
        return HAL_EDATA;
    *sraw_voc = (uint16_t)((uint16_t)rx[0] << 8 | rx[1]);
    *sraw_nox = (uint16_t)((uint16_t)rx[3] << 8 | rx[4]);
    return HAL_OK;
}

int sgp41_heater_off(hal_i2c bus, uint8_t address) {
    static const uint8_t OFF[2] = {CMD_HEATER_OFF >> 8, CMD_HEATER_OFF & 0xFFu};
    return send_cmd(bus, address, OFF, sizeof OFF);
}
