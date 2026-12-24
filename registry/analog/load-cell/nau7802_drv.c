#include "nau7802_drv.h"

static int set(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(bus, address, out, 2);
}

/* Waits until `mask` of a register is `value`. */
static int until(hal_i2c bus, uint8_t address, uint8_t reg, uint8_t mask, uint8_t value, int ms) {
    for (;; ms--) {
        uint8_t in;
        int e = hal_i2c_write_read(bus, address, &reg, 1, &in, 1);
        if (e || (in & mask) == value)
            return e;
        if (ms <= 0)
            return HAL_ETIMEOUT;
        hal_sleep_ms(1);
    }
}

int nau7802_start(hal_i2c bus, uint8_t address, nau7802_volts volts, nau7802_rate rate) {
    int e = set(bus, address, 0x00, 0x01);
    if (!e)
        e = set(bus, address, 0x00, 0x02);
    if (!e)
        e = until(bus, address, 0x00, 0x08, 0x08, 5);
    const uint8_t wanted[][2] = {
        {0x01, (uint8_t)(volts << 3 | 7)}, /* gain of 128 */
        {0x02, (uint8_t)(rate << 4)},
        {0x15, 0x30}, /* as section 9.1 asks */
        {0x00, 0x86}, /* analog half and regulator */
    };
    for (unsigned i = 0; !e && i < sizeof wanted / sizeof *wanted; i++)
        e = set(bus, address, wanted[i][0], wanted[i][1]);
    if (!e) {
        hal_sleep_ms(10); /* the regulator charges its capacitor */
        e = set(bus, address, 0x00, 0x96);
    }
    if (!e)
        e = set(bus, address, 0x02, (uint8_t)(rate << 4 | 4));
    if (!e)
        e = until(bus, address, 0x02, 0x04, 0, 2000);
    return e;
}

int nau7802_read(hal_i2c bus, uint8_t address, int32_t *out) {
    const uint8_t control = 0x00, result = 0x12;
    uint8_t in[3];
    int e = hal_i2c_write_read(bus, address, &control, 1, in, 1);
    if (e)
        return e;
    if (!(in[0] & 0x20))
        return 0;
    e = hal_i2c_write_read(bus, address, &result, 1, in, 3);
    if (e)
        return e;
    *out = (int32_t)((uint32_t)in[0] << 24 | (uint32_t)in[1] << 16 | (uint32_t)in[2] << 8) >> 8;
    return 1;
}
