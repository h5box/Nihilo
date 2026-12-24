#include "husb238_drv.h"

enum { STATUS0 = 0x00, OFFERS = 0x02, SELECT = 0x08, COMMAND = 0x09 };
enum { DETECTED = 0x80, GO_REQUEST = 0x01 };

static const uint8_t VOLTS[] = {5, 9, 12, 15, 18, 20};
static const uint8_t CHOICES[] = {0x10, 0x20, 0x30, 0x80, 0x90, 0xa0};
enum { KINDS = sizeof VOLTS };

static int32_t milliamps_of(uint8_t code) {
    static const uint16_t MILLIAMPS[] = {500,  700,  1000, 1250, 1500, 1750, 2000, 2250,
                                         2500, 2750, 3000, 3250, 3500, 4000, 4500, 5000};
    return MILLIAMPS[code & 15];
}

static int get(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t *value) {
    return hal_i2c_write_read(bus, address, &reg, 1, value, 1);
}

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t bytes[] = {reg, value};
    return hal_i2c_write(bus, address, bytes, sizeof bytes);
}

static int kind(int volts) {
    for (int k = 0; k < KINDS; k++)
        if (VOLTS[k] == volts)
            return k;
    return -1;
}

int husb238_contract(hal_i2c bus, uint8_t address, int *volts, int32_t *milliamps) {
    uint8_t status;
    int e = get(bus, address, STATUS0, &status);
    if (e)
        return e;
    int k = status >> 4;
    *volts = k >= 1 && k <= KINDS ? VOLTS[k - 1] : 0;
    *milliamps = *volts ? milliamps_of(status) : 0;
    return HAL_OK;
}

int husb238_offer(hal_i2c bus, uint8_t address, int volts, int32_t *milliamps) {
    int k = kind(volts);
    uint8_t offer;
    if (k < 0)
        return HAL_EDATA;
    int e = get(bus, address, (uint8_t)(OFFERS + k), &offer);
    if (!e)
        *milliamps = offer & DETECTED ? milliamps_of(offer) : 0;
    return e;
}

int husb238_ask(hal_i2c bus, uint8_t address, int volts) {
    int32_t milliamps;
    int e = husb238_offer(bus, address, volts, &milliamps);
    if (e)
        return e;
    if (!milliamps)
        return HAL_EDATA;
    e = set(bus, address, SELECT, CHOICES[kind(volts)]);
    return e ? e : set(bus, address, COMMAND, GO_REQUEST);
}
