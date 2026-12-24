#include "mlx90614_drv.h"

enum { OWN = 0x06, OBJECT = 0x07, EMISSIVITY = 0x24 };

/* CRC-8 with x^8 + x^2 + x + 1 over all bytes, the addresses included. */
static uint8_t pec(uint8_t crc, const uint8_t *data, int n) {
    while (n--) {
        crc ^= *data++;
        for (int i = 0; i < 8; i++)
            crc = (uint8_t)(crc & 0x80 ? crc << 1 ^ 7 : crc << 1);
    }
    return crc;
}

static int word(hal_i2c bus, uint8_t address, uint8_t command, uint16_t *v) {
    uint8_t b[6] = {(uint8_t)(address << 1), command, (uint8_t)(address << 1 | 1)};
    int e = hal_i2c_write_read(bus, address, &command, 1, b + 3, 3);
    if (e) /* a bus that was held since a reset is free now */
        e = hal_i2c_write_read(bus, address, &command, 1, b + 3, 3);
    if (e)
        return e;
    if (pec(0, b, 5) != b[5])
        return HAL_EDATA;
    *v = (uint16_t)(b[3] | b[4] << 8);
    return HAL_OK;
}

static int cell(hal_i2c bus, uint8_t address, uint8_t command, uint16_t v) {
    uint8_t b[5] = {(uint8_t)(address << 1), command, (uint8_t)v, (uint8_t)(v >> 8)};
    b[4] = pec(0, b, 4);
    int e = hal_i2c_write(bus, address, b + 1, 4);
    hal_sleep_ms(12); /* 5 ms, and 10 on the safe side */
    return e;
}

int mlx90614_read(hal_i2c bus, uint8_t address, int32_t *surface_centi, int32_t *own_centi) {
    uint16_t surface, own;
    int e = word(bus, address, OBJECT, &surface);
    if (!e)
        e = word(bus, address, OWN, &own);
    if (e)
        return e;
    /* The highest bit says that it is wrong; 0 stands there before the first result. */
    if (!surface || !own || (surface | own) & 0x8000)
        return HAL_EDATA;
    *surface_centi = surface * 2 - 27315;
    *own_centi = own * 2 - 27315;
    return HAL_OK;
}

int mlx90614_emissivity(hal_i2c bus, uint8_t address, uint32_t thousandths) {
    uint16_t is, want = (uint16_t)((65535 * thousandths + 500) / 1000);
    if (thousandths < 100 || thousandths > 1000)
        return HAL_ERANGE;
    int e = word(bus, address, EMISSIVITY, &is);
    if (e || is == want)
        return e;
    e = cell(bus, address, EMISSIVITY, 0);
    if (!e)
        e = cell(bus, address, EMISSIVITY, want);
    if (!e)
        e = word(bus, address, EMISSIVITY, &is);
    return e ? e : is == want ? HAL_OK : HAL_EDATA;
}
