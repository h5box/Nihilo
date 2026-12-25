/* Driver for the TI DRV2605L ERM/LRA haptic driver over I2C on any hal.h. */
#ifndef DRV2605L_DRV_H
#define DRV2605L_DRV_H

#include "hal.h"

#define DRV2605L_ADDR 0x5au
#define DRV2605L_DEVICE_ID 7u

enum {
    DRV2605L_REG_STATUS = 0x00,
    DRV2605L_REG_MODE = 0x01,
    DRV2605L_REG_RTP_INPUT = 0x02,
    DRV2605L_REG_LIBRARY = 0x03,
    DRV2605L_REG_WAVESEQ1 = 0x04,
    DRV2605L_REG_GO = 0x0c,
    DRV2605L_REG_RATED_V = 0x16,
    DRV2605L_REG_OD_CLAMP = 0x17,
    DRV2605L_REG_FEEDBACK = 0x1a,
    DRV2605L_REG_CONTROL3 = 0x1d,
    DRV2605L_REG_VBAT = 0x21,
};

enum {
    DRV2605L_MODE_INTTRIG = 0,
    DRV2605L_MODE_EXTTRIG_EDGE = 1,
    DRV2605L_MODE_EXTTRIG_LVL = 2,
    DRV2605L_MODE_PWMANALOG = 3,
    DRV2605L_MODE_AUDIOVIBE = 4,
    DRV2605L_MODE_REALTIME = 5,
    DRV2605L_MODE_DIAGNOS = 6,
    DRV2605L_MODE_AUTOCAL = 7,
};

enum {
    DRV2605L_STAT_OC_DETECT = 1 << 0,
    DRV2605L_STAT_OVER_TEMP = 1 << 1,
    DRV2605L_STAT_DIAG_FAIL = 1 << 3,
};

/* Verifies DEVICE_ID == 7, exits standby into internal trigger mode, and selects library 1 (ERM A). */
int drv2605l_init(hal_i2c bus, uint8_t addr);

/* Selects mode (DRV2605L_MODE_*), clearing STANDBY. */
int drv2605l_set_mode(hal_i2c bus, uint8_t addr, uint8_t mode);

/* Enters RTP mode (5) and drives signed amplitude (-127..127). */
int drv2605l_set_rtp(hal_i2c bus, uint8_t addr, int8_t amplitude);

/* Queues one ROM library waveform (1..123) in slot 1, terminates slot 2, and asserts GO. */
int drv2605l_play_effect(hal_i2c bus, uint8_t addr, uint8_t effect);

/* Returns 1 if GO is still set, 0 if idle, or a negative HAL_E* error. */
int drv2605l_busy(hal_i2c bus, uint8_t addr);

/* Runs actuator diagnostic routine (MODE=6), waits for GO to clear, and stores STATUS in *status. */
int drv2605l_diagnose(hal_i2c bus, uint8_t addr, uint8_t *status);

/* Reads VBAT monitor (0x21) in millivolts (valid while actively playing a waveform). */
int drv2605l_read_vbat_mv(hal_i2c bus, uint8_t addr, uint16_t *mv);

#endif
