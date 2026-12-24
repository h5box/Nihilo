/* Driver for the TI BQ76952 on any hal.h. */
#ifndef BQ76952_DRV_H
#define BQ76952_DRV_H

#include "hal.h"

#define BQ76952_ADDRESS 0x08

/* What the chip has to know about the battery, and when it shall open the transistors. */
typedef struct {
    /* Bit 0 for the cell between VC1 and VC0. Inputs without a cell are tied to their neighbour. */
    uint16_t cells;
    uint32_t shunt_microohms; /* 100 to 10000, the chip is made for 1000 */
    uint16_t low_mv, high_mv; /* of a cell: 1012 to 4048 and 1012 to 5566, in steps of 50.6 */
    uint32_t charge_ma;       /* 4 to 124 mV across the shunt, for 20 ms */
    uint32_t discharge_ma;    /* 4 to 200 mV across the shunt, for 20 ms */
    uint32_t short_ma;        /* 10 to 500 mV; the chip takes the step below, for 15 us */
    bool thermistor;          /* 103AT at TS1: nothing flows above 60 C or below 0 C */
    bool balance;             /* highest cell down, above 3.9 V and 40 mV over the lowest */
} bq76952_pack;

/* All return 0 or a negative HAL_E* code. */

/* The chip forgets everything with its supply: after every power-up. Then it shuts the
 * transistors by itself when nothing speaks against it, and ALERT goes low for a fault.
 * HAL_ERANGE for a limit that it cannot have, HAL_EDATA if it is another chip. */
int bq76952_setup(hal_i2c bus, uint8_t address, const bq76952_pack *pack);

/* Whether it has lost the settings: 1 or 0. */
int bq76952_forgot(hal_i2c bus, uint8_t address);

/* Of `faults` and `transistors`. */
#define BQ76952_CELL_LOW 0x04u
#define BQ76952_CELL_HIGH 0x08u
#define BQ76952_CHARGE_CURRENT 0x10u
#define BQ76952_DISCHARGE_CURRENT 0x20u
#define BQ76952_SHORT 0x80u
#define BQ76952_COLD 0x0300u
#define BQ76952_HOT 0x3000u
#define BQ76952_CHG 0x01u
#define BQ76952_DSG 0x04u

typedef struct {
    uint16_t cell_mv[16];
    uint32_t stack_mv, pack_mv; /* in steps of 10 */
    int32_t milliamps;          /* in steps of 10, less than 0 while the battery is used */
    int16_t decidegrees;        /* at TS1, 0.1 C */
    uint32_t faults;
    uint8_t transistors;
} bq76952_reading;
int bq76952_read(hal_i2c bus, uint8_t address, bq76952_reading *out);

/* Lets the chip shut the transistors, or keeps them open. */
int bq76952_allow(hal_i2c bus, uint8_t address, bool charge, bool discharge);

/* The cells that are being balanced, bit 0 for the lowest. */
int bq76952_balanced(hal_i2c bus, uint8_t address, uint16_t *cells);

#endif
