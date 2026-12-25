#include "tmc2226_drv.h"

/* Datasheet section 4.2: CRC-8/ATM (x^8 + x^2 + x + 1), LSB-first per byte. */
static uint8_t tmc_crc(const uint8_t *bytes, size_t n) {
    uint8_t crc = 0;
    for (size_t i = 0; i < n; i++) {
        uint8_t b = bytes[i];
        for (int bit = 0; bit < 8; bit++) {
            uint8_t msb = (uint8_t)((crc >> 7) ^ (b & 1u));
            crc = (uint8_t)(crc << 1);
            if (msb)
                crc ^= 0x07u;
            b >>= 1;
        }
    }
    return crc;
}

int tmc2226_init(hal_half port, uint32_t baud) {
    return hal_half_init(port, baud, HAL_NO_PIN);
}

int tmc2226_write(hal_half port, uint8_t addr, uint8_t reg, uint32_t value) {
    if (addr > 3 || reg > 0x7fu)
        return HAL_ERANGE;
    uint8_t frame[8] = {
        0x05u,
        addr,
        (uint8_t)(reg | 0x80u),
        (uint8_t)(value >> 24),
        (uint8_t)(value >> 16),
        (uint8_t)(value >> 8),
        (uint8_t)value,
        0,
    };
    frame[7] = tmc_crc(frame, 7);
    hal_half_write(port, frame, sizeof frame);
    hal_delay_us(200);
    return HAL_OK;
}

int tmc2226_read(hal_half port, uint8_t addr, uint8_t reg, uint32_t *out) {
    if (addr > 3 || reg > 0x7fu)
        return HAL_ERANGE;
    while (hal_half_get(port) >= 0) {
    }
    uint8_t req[4] = {0x05u, addr, reg, 0};
    req[3] = tmc_crc(req, 3);
    hal_half_write(port, req, sizeof req);

    uint8_t reply[8];
    size_t got = 0;
    uint32_t start = hal_millis();
    while (got < sizeof reply) {
        int ch = hal_half_get(port);
        if (ch >= 0) {
            /* Resync if an echo or stray byte precedes the 0x05 sync nibble. */
            if (got == 0 && (ch & 0x0f) != 0x05)
                continue;
            reply[got++] = (uint8_t)ch;
            /* If the wire echoed our 4-byte request (reply[1] == addr), discard the echo. */
            if (got == 4 && reply[1] == addr && reply[2] == reg && reply[3] == req[3])
                got = 0;
            continue;
        }
        if (hal_millis() - start > 20u)
            return HAL_ETIMEOUT;
    }
    hal_delay_us(200);
    if (reply[1] != 0xffu || reply[2] != reg || tmc_crc(reply, 7) != reply[7])
        return HAL_EDATA;
    *out = ((uint32_t)reply[3] << 24) | ((uint32_t)reply[4] << 16) | ((uint32_t)reply[5] << 8) | reply[6];
    return HAL_OK;
}

int tmc2226_set_current(hal_half port, uint8_t addr, uint8_t irun, uint8_t ihold, uint8_t delay) {
    if (irun > 31 || ihold > 31 || delay > 15)
        return HAL_ERANGE;
    uint32_t v = ((uint32_t)delay << 16) | ((uint32_t)irun << 8) | ihold;
    return tmc2226_write(port, addr, TMC2226_REG_IHOLD_IRUN, v);
}

int tmc2226_set_vactual(hal_half port, uint8_t addr, int32_t vactual) {
    return tmc2226_write(port, addr, TMC2226_REG_VACTUAL, (uint32_t)vactual & 0x00ffffffu);
}
