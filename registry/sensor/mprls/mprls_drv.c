/* Portable I2C driver for Honeywell MPRLS0025PA00001A (32332628-L-EN, Tables 15-17, Sec. 8.0). */
#include "mprls_drv.h"

#define MPRLS_OUT_MIN 1677722u      /* 10% of 2^24 */
#define MPRLS_OUT_SPAN 13421772u    /* 80% of 2^24 (15099494 - 1677722) */
#define MPRLS_FULL_SCALE_PA 172369u /* 25 psi in pascals (25 * 6894.757) */

int mprls_read_pa(hal_i2c bus, uint8_t addr, uint32_t *pressure_pa, uint32_t *raw24) {
    static const uint8_t cmd[3] = {0xAAu, 0x00u, 0x00u};
    int r = hal_i2c_write(bus, addr, cmd, sizeof(cmd));
    if (r != HAL_OK)
        return r;

    /* Table 7 p. 6: max active time 4.839 ms; wait 5 ms then poll busy bit up to 5 ms more. */
    hal_sleep_ms(5);
    uint8_t buf[4] = {0, 0, 0, 0};
    for (int tries = 0; tries < 6; tries++) {
        r = hal_i2c_read(bus, addr, buf, sizeof(buf));
        if (r != HAL_OK)
            return r;
        if ((buf[0] & MPRLS_STATUS_BUSY) == 0u)
            break;
        hal_sleep_ms(1);
    }

    if ((buf[0] & MPRLS_STATUS_POWER) == 0u || (buf[0] & MPRLS_STATUS_BUSY) != 0u ||
        (buf[0] & (MPRLS_STATUS_INTEGRITY | MPRLS_STATUS_SAT)) != 0u)
        return HAL_EDATA;

    uint32_t raw = ((uint32_t)buf[1] << 16) | ((uint32_t)buf[2] << 8) | (uint32_t)buf[3];
    if (raw24)
        *raw24 = raw;
    if (pressure_pa) {
        if (raw <= MPRLS_OUT_MIN) {
            *pressure_pa = 0u;
        } else {
            uint64_t num = (uint64_t)(raw - MPRLS_OUT_MIN) * (uint64_t)MPRLS_FULL_SCALE_PA + (MPRLS_OUT_SPAN / 2u);
            *pressure_pa = (uint32_t)(num / (uint64_t)MPRLS_OUT_SPAN);
        }
    }
    return HAL_OK;
}
