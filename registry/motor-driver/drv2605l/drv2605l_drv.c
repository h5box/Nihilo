#include "drv2605l_drv.h"

static int wr(hal_i2c bus, uint8_t addr, uint8_t reg, uint8_t val) {
    const uint8_t out[2] = {reg, val};
    return hal_i2c_write(bus, addr, out, sizeof out);
}

static int rd(hal_i2c bus, uint8_t addr, uint8_t reg, uint8_t *val) {
    return hal_i2c_write_read(bus, addr, &reg, 1, val, 1);
}

int drv2605l_init(hal_i2c bus, uint8_t addr) {
    uint8_t st = 0;
    int e = rd(bus, addr, DRV2605L_REG_STATUS, &st);
    if (e)
        return e;
    if ((st >> 5) != DRV2605L_DEVICE_ID)
        return HAL_EDATA;
    e = wr(bus, addr, DRV2605L_REG_MODE, DRV2605L_MODE_INTTRIG);
    if (e)
        return e;
    return wr(bus, addr, DRV2605L_REG_LIBRARY, 1);
}

int drv2605l_set_mode(hal_i2c bus, uint8_t addr, uint8_t mode) {
    if (mode > 7)
        return HAL_ERANGE;
    return wr(bus, addr, DRV2605L_REG_MODE, mode);
}

int drv2605l_set_rtp(hal_i2c bus, uint8_t addr, int8_t amplitude) {
    int e = wr(bus, addr, DRV2605L_REG_RTP_INPUT, (uint8_t)amplitude);
    if (e)
        return e;
    return wr(bus, addr, DRV2605L_REG_MODE, DRV2605L_MODE_REALTIME);
}

int drv2605l_play_effect(hal_i2c bus, uint8_t addr, uint8_t effect) {
    if (effect == 0 || effect > 123)
        return HAL_ERANGE;
    const uint8_t seq[3] = {DRV2605L_REG_WAVESEQ1, effect, 0};
    int e = hal_i2c_write(bus, addr, seq, sizeof seq);
    if (e)
        return e;
    e = wr(bus, addr, DRV2605L_REG_MODE, DRV2605L_MODE_INTTRIG);
    if (e)
        return e;
    return wr(bus, addr, DRV2605L_REG_GO, 1);
}

int drv2605l_busy(hal_i2c bus, uint8_t addr) {
    uint8_t go = 0;
    int e = rd(bus, addr, DRV2605L_REG_GO, &go);
    if (e)
        return e;
    return (go & 1u) != 0;
}

int drv2605l_diagnose(hal_i2c bus, uint8_t addr, uint8_t *status) {
    int e = wr(bus, addr, DRV2605L_REG_MODE, DRV2605L_MODE_DIAGNOS);
    if (e)
        return e;
    e = wr(bus, addr, DRV2605L_REG_GO, 1);
    if (e)
        return e;
    for (int i = 0; i < 40; i++) {
        hal_sleep_ms(2);
        int busy = drv2605l_busy(bus, addr);
        if (busy < 0)
            return busy;
        if (!busy)
            return rd(bus, addr, DRV2605L_REG_STATUS, status);
    }
    return HAL_ETIMEOUT;
}

int drv2605l_read_vbat_mv(hal_i2c bus, uint8_t addr, uint16_t *mv) {
    uint8_t raw = 0;
    int e = rd(bus, addr, DRV2605L_REG_VBAT, &raw);
    if (e)
        return e;
    *mv = (uint16_t)(((uint32_t)raw * 5600u + 127u) / 255u);
    return HAL_OK;
}
