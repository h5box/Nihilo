/* Portable SPI Mode 0 + CRC-8 driver for TI BQ7694203/BQ7694204 (SLUSE14B Sec. 14.3). */
#ifndef BQ76942_DRV_H
#define BQ76942_DRV_H

#include "hal.h"
#include "hal_spi.h"

#define BQ76942_DEVICE_NUMBER 0x7694u

/* Pack thresholds written during bq76942_setup(). */
typedef struct {
    uint16_t cells;           /* Bitmask of active cells (bit 0 = Cell 1 .. bit 9 = Cell 10) */
    uint32_t shunt_microohms; /* 100 to 10000 uOhm (typically 1000 uOhm = 1 mOhm) */
    uint16_t low_mv;          /* Cell undervoltage threshold (1012..4048 mV, 50.6 mV steps) */
    uint16_t high_mv;         /* Cell overvoltage threshold (1012..5566 mV, 50.6 mV steps) */
    uint32_t discharge_ma;    /* Overcurrent in discharge (OCD1) threshold */
    uint32_t short_ma;        /* Short-circuit in discharge (SCD) threshold */
    bool balance;             /* Enable automatic balancing of highest cell */
} bq76942_pack;

/* Fault and FET status bitmasks matching Safety Status A/B and FET Status registers. */
#define BQ76942_CELL_LOW 0x04u
#define BQ76942_CELL_HIGH 0x08u
#define BQ76942_DISCHARGE_CURRENT 0x20u
#define BQ76942_SHORT 0x80u
#define BQ76942_CHG 0x01u
#define BQ76942_DSG 0x04u

typedef struct {
    uint16_t cell_mv[10];
    uint32_t stack_mv;
    uint32_t pack_mv;
    int32_t milliamps;
    uint32_t faults;
    uint8_t transistors;
} bq76942_reading;

/* Initializes SPI Mode 0 (<= 2 MHz) and CS pin for BQ7694203/BQ7694204. */
int bq76942_init(hal_spi bus, hal_pin cs, uint32_t hertz);

/* Low-level 24-bit SPI Mode 0 + CRC-8 register access. */
int bq76942_read_reg(hal_spi bus, hal_pin cs, uint8_t reg, uint8_t *out);
int bq76942_write_reg(hal_spi bus, hal_pin cs, uint8_t reg, uint8_t val);

/* Verifies DEVICE_NUMBER (0x7694), configures thresholds in CONFIG_UPDATE mode, and enables autonomous FETs. */
int bq76942_setup(hal_spi bus, hal_pin cs, const bq76942_pack *pack);

/* Reads all 10 cells, stack/PACK voltages, CC2 current, Safety Status A, and FET Status. */
int bq76942_read(hal_spi bus, hal_pin cs, bq76942_reading *out);

/* Enables or blocks CHG and DSG FETs via FET_CONTROL (0x0097). */
int bq76942_allow(hal_spi bus, hal_pin cs, bool charge, bool discharge);

#endif
