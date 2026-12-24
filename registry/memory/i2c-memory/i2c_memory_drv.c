#include "i2c_memory_drv.h"

/* Bytes sent at once. A divisor of every page that is longer. */
#define PIECE 32
/* A write takes 5 ms at most; the first of these may be short. */
#define PATIENCE_MS 7

static size_t put_address(i2c_memory chip, uint32_t at, uint8_t *out) {
    size_t n = 0;
    if (chip.pointer > 1)
        out[n++] = (uint8_t)(at >> 8);
    out[n++] = (uint8_t)at;
    return n;
}

static bool is_inside(i2c_memory chip, uint32_t at, size_t n) {
    return at <= chip.bytes && n <= chip.bytes - at;
}

int i2c_memory_read(hal_i2c bus, uint8_t address, i2c_memory chip, uint32_t at, uint8_t *to, size_t n) {
    uint8_t out[2];
    if (!is_inside(chip, at, n))
        return HAL_ERANGE;
    return n ? hal_i2c_write_read(bus, address, out, put_address(chip, at, out), to, n) : HAL_OK;
}

/* While it writes, nobody answers to the address. */
static int wait(hal_i2c bus, uint8_t address, i2c_memory chip, uint32_t at) {
    uint8_t out[2];
    size_t n = put_address(chip, at, out);
    int e = HAL_ENACK;
    for (int i = 0; i <= PATIENCE_MS && e == HAL_ENACK; i++) {
        if (i)
            hal_sleep_ms(1);
        e = hal_i2c_write(bus, address, out, n);
    }
    return e;
}

int i2c_memory_write(hal_i2c bus, uint8_t address, i2c_memory chip, uint32_t at, const uint8_t *from, size_t n) {
    if (!is_inside(chip, at, n))
        return HAL_ERANGE;
    uint32_t piece = chip.page && chip.page < PIECE ? chip.page : PIECE;
    while (n) {
        uint8_t out[2 + PIECE];
        size_t head = put_address(chip, at, out);
        size_t now = piece - (at & (piece - 1)); /* behind the end of a page it would begin again */
        if (now > n)
            now = n;
        for (size_t i = 0; i < now; i++)
            out[head + i] = from[i];
        int e = hal_i2c_write(bus, address, out, head + now);
        if (!e && chip.page)
            e = wait(bus, address, chip, at);
        if (e)
            return e;
        at += (uint32_t)now;
        from += now;
        n -= now;
    }
    return HAL_OK;
}
