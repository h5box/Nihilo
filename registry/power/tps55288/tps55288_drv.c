#include "tps55288_drv.h"

enum { ADDRESS = 0x74, REF = 0x00, IOUT_LIMIT = 0x02, CABLE = 0x05, MODE = 0x06, STATUS = 0x07 };
enum { LIMIT_EN = 0x80, SC_MASK = 0x80, OCP_MASK = 0x40, OVP_MASK = 0x20, CDC = 0x07, OE = 0x80, DISCHG = 0x10 };

static int get(hal_i2c bus, uint8_t reg, uint8_t *value) {
    return hal_i2c_write_read(bus, ADDRESS, &reg, 1, value, 1);
}

static int set(hal_i2c bus, uint8_t reg, uint8_t value) {
    const uint8_t b[] = {reg, value};
    return hal_i2c_write(bus, ADDRESS, b, sizeof b);
}

/* While the output or its limit is switched on, the chip must not report the current (page 31). */
static int without_ocp(hal_i2c bus, uint8_t reg, uint8_t value) {
    uint8_t cable;
    int e = get(bus, CABLE, &cable);
    if (!e)
        e = set(bus, CABLE, (uint8_t)(cable & ~OCP_MASK));
    if (!e)
        e = set(bus, reg, value);
    return e ? e : set(bus, CABLE, cable | OCP_MASK);
}

int tps55288_set_volts(hal_i2c bus, uint16_t mv) {
    if (mv < 800 || mv > 21200)
        return HAL_ERANGE;
    /* 45 mV and 1.129 mV for each step of the reference, and 0.0564 of the output is compared with it. */
    uint32_t step = (mv * 564u - 450000u + 5645u) / 11290u;
    const uint8_t b[] = {REF, (uint8_t)step, (uint8_t)(step >> 8)};
    return hal_i2c_write(bus, ADDRESS, b, sizeof b);
}

int tps55288_set_amps(hal_i2c bus, uint16_t ma) {
    if (ma > 6350)
        return HAL_ERANGE;
    return without_ocp(bus, IOUT_LIMIT, ma ? (uint8_t)(LIMIT_EN | ma / 50) : 0);
}

int tps55288_set_cable(hal_i2c bus, uint8_t tenths) {
    uint8_t cable;
    if (tenths > 7)
        return HAL_ERANGE;
    int e = get(bus, CABLE, &cable);
    return e ? e : set(bus, CABLE, (uint8_t)((cable & ~CDC) | tenths));
}

int tps55288_on(hal_i2c bus, bool on) {
    uint8_t mode;
    int e = get(bus, MODE, &mode);
    if (e)
        return e;
    return on ? without_ocp(bus, MODE, mode | OE) : set(bus, MODE, (uint8_t)((mode & ~OE) | DISCHG));
}

int tps55288_look(hal_i2c bus, tps55288_state *s) {
    uint8_t status;
    int e = get(bus, STATUS, &status);
    if (e)
        return e;
    s->faults = status & (SC_MASK | OCP_MASK | OVP_MASK);
    s->boosts = (status & 3) == 0;
    s->both = (status & 3) == 2;
    return 0;
}
