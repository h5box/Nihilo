/* Portable I2C driver for Vishay VCNL4040 proximity and ambient light sensor. */
#ifndef VCNL4040_DRV_H
#define VCNL4040_DRV_H

#include "hal.h"

#define VCNL4040_ADDR 0x60u
#define VCNL4040_DEVICE_ID 0x0186u

/* 8-bit command codes (Table 1 p. 9, Table 13 p. 11). All registers are 16-bit LSB-first words. */
#define VCNL4040_CMD_ALS_CONF 0x00u
#define VCNL4040_CMD_ALS_THDH 0x01u
#define VCNL4040_CMD_ALS_THDL 0x02u
#define VCNL4040_CMD_PS_CONF12 0x03u
#define VCNL4040_CMD_PS_CONF3MS 0x04u
#define VCNL4040_CMD_PS_CANC 0x05u
#define VCNL4040_CMD_PS_THDL 0x06u
#define VCNL4040_CMD_PS_THDH 0x07u
#define VCNL4040_CMD_PS_DATA 0x08u
#define VCNL4040_CMD_ALS_DATA 0x09u
#define VCNL4040_CMD_WHITE_DATA 0x0Au
#define VCNL4040_CMD_INT_FLAG 0x0Bu
#define VCNL4040_CMD_ID 0x0Cu

/* INT_Flag bit masks (upper byte of command 0x0B, Table 13 p. 11). */
#define VCNL4040_INT_PS_AWAY (1u << 0)
#define VCNL4040_INT_PS_CLOSE (1u << 1)
#define VCNL4040_INT_ALS_HIGH (1u << 4)
#define VCNL4040_INT_ALS_LOW (1u << 5)

int vcnl4040_read_word(hal_i2c bus, uint8_t cmd, uint16_t *out);
int vcnl4040_write_word(hal_i2c bus, uint8_t cmd, uint16_t val);

/* Verifies Device ID (0x0186) and powers on ALS (80 ms, 0.1 lx/step) and PS (12-bit, 200 mA IRED). */
int vcnl4040_init(hal_i2c bus);

int vcnl4040_read_ps(hal_i2c bus, uint16_t *counts);
int vcnl4040_read_als(hal_i2c bus, uint16_t *counts);
int vcnl4040_read_int_flags(hal_i2c bus, uint8_t *flags);

#endif
