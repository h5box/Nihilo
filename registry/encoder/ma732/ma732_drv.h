/* Driver for the MPS MagAlpha MA732 contactless angle sensor over SPI on any hal_spi.h. */
#ifndef MA732_DRV_H
#define MA732_DRV_H

#include "hal_spi.h"

/* Power-up time before first valid reading at default FW=119 (datasheet p. 5: 12 ms). */
#define MA732_START_MS 12
/* NVM write burn time between write request and verify frame (datasheet p. 11: 20 ms min). */
#define MA732_NVM_WAIT_MS 21

enum {
    MA732_REG_Z_LOW = 0x00,
    MA732_REG_Z_HIGH = 0x01,
    MA732_REG_BCT = 0x02,
    MA732_REG_ET = 0x03,
    MA732_REG_PPT_ILIP = 0x04,
    MA732_REG_PPT_HIGH = 0x05,
    MA732_REG_MAG_TH = 0x06,
    MA732_REG_RD = 0x09,
    MA732_REG_FW = 0x0e,
    MA732_REG_HYS = 0x10,
    MA732_REG_STATUS = 0x1b,
};

enum {
    MA732_ETX = 1 << 0,
    MA732_ETY = 1 << 1,
};

enum {
    MA732_FIELD_OK = 0,
    MA732_FIELD_LOW = 1 << 0,
    MA732_FIELD_HIGH = 1 << 1,
};

/* Configures SPI mode 3 and raises CS. Sleeps MA732_START_MS so the sensor is ready. */
int ma732_init(hal_spi bus, hal_pin cs, uint32_t hertz);

/* Returns the 16-bit serial angle word (0..65535, full 14-bit effective resolution in MSBs). */
uint16_t ma732_read_angle16(hal_spi bus, hal_pin cs);

/* Returns the 14-bit angle (0..16383) from a single 16-bit SPI read. */
uint16_t ma732_read_angle14(hal_spi bus, hal_pin cs);

/* Reads one 8-bit configuration or status register (two 16-bit frames with >= 750 ns gap). */
int ma732_read_reg(hal_spi bus, hal_pin cs, uint8_t reg, uint8_t *out);

/* Writes one 8-bit NVM register, sleeps MA732_NVM_WAIT_MS, and verifies the echoed value. */
int ma732_write_reg(hal_spi bus, hal_pin cs, uint8_t reg, uint8_t value);

/* Configures side-shaft elliptical correction: writes BCT (0x02) and ET (0x03) to NVM. */
int ma732_set_bct(hal_spi bus, hal_pin cs, uint8_t bct, uint8_t et_mask);

/* Reads register 27 and returns a bitmask of MA732_FIELD_LOW / MA732_FIELD_HIGH. */
int ma732_field_status(hal_spi bus, hal_pin cs);

#endif
