#include "mcp3421_drv.h"

enum { READY = 0x80 };

int mcp3421_read(hal_i2c bus, uint8_t address, mcp3421_bits bits, mcp3421_gain gain, int32_t *nanovolts) {
    /* Longest conversion in ms, by its slowest clock, and the typical one. */
    static const uint16_t longest[4] = {6, 23, 91, 364}, typical[4] = {4, 16, 66, 266};
    uint8_t config = (uint8_t)(READY | bits << 2 | gain), in[4] = {0};
    size_t n = bits == MCP3421_18BIT ? 4 : 3;
    int e = hal_i2c_write(bus, address, &config, 1);
    if (e)
        return e;
    uint32_t begin = hal_millis();
    hal_sleep_ms(typical[bits]);
    for (;;) {
        /* Asked first: a result that comes while this is read counts for the next time. */
        bool late = hal_millis() - begin > longest[bits] + 1u;
        e = hal_i2c_read(bus, address, in, n);
        if (e)
            return e;
        if (!(in[n - 1] & READY))
            break;
        if (late)
            return HAL_ETIMEOUT;
        hal_sleep_ms(1);
    }
    uint32_t raw = (uint32_t)in[0] << 24 | (uint32_t)in[1] << 16 | (n == 4 ? (uint32_t)in[2] << 8 : 0);
    int32_t steps = (int32_t)raw / (n == 4 ? 256 : 65536);
    /* 15625 nV for 18 bits, and four times as much for each two bits less; at most 2048 million. */
    *nanovolts = steps * (15625 << (2 * (3 - bits))) / (1 << gain);
    return 0;
}
