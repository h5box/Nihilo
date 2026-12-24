/* Driver for the TI BQ76920, BQ76930 and BQ76940 on any hal.h. */
#ifndef BQ769X0_DRV_H
#define BQ769X0_DRV_H

#include "hal.h"

typedef struct {
    hal_i2c bus;     /* 100 kHz at most */
    uint8_t address; /* 0x08, or 0x18 */
    bool crc;        /* whether the order number ends in 1, 3 or 7: then every byte is checked */
    uint8_t inputs;  /* 5, 10 or 15 */
    uint32_t shunt_microohms;
    /* Filled in by bq769x0_setup: what the factory measured. */
    uint16_t gain;  /* uV */
    int16_t offset; /* mV */
} bq769x0;

/* What opens the transistors without the host. */
typedef struct {
    uint16_t low_mv, high_mv; /* of a cell: 1600 to 3000 for 4 s, 3300 to 4600 for 2 s */
    uint32_t discharge_ma;    /* 8.4 to 100 mV across the shunt */
    uint16_t discharge_ms;    /* for so long: 8 to 1280 */
    uint32_t short_ma;        /* 22.2 to 200 mV */
    uint16_t short_us;        /* 70 to 400 */
} bq769x0_limits;

/* All return 0 or a negative HAL_E* code. */

/* The chip sleeps until somebody lifts TS1, and does not answer before. Then it has forgotten all
 * this. It takes the step below a current and above a time, but no longer time than there is.
 * Both transistors stay open. HAL_ERANGE for a limit it cannot have. */
int bq769x0_setup(bq769x0 *chip, const bq769x0_limits *limits);

/* Of `status`. */
#define BQ769X0_DISCHARGE_CURRENT 0x01u
#define BQ769X0_SHORT 0x02u
#define BQ769X0_CELL_HIGH 0x04u
#define BQ769X0_CELL_LOW 0x08u
#define BQ769X0_ALERT_FROM_OUTSIDE 0x10u
#define BQ769X0_UPSET 0x20u
#define BQ769X0_NEW_CURRENT 0x80u
/* Of `transistors`. */
#define BQ769X0_CHG 0x01u
#define BQ769X0_DSG 0x02u

typedef struct {
    uint16_t cell_mv[15]; /* 0 for inputs that are tied together */
    uint32_t stack_mv;
    int32_t milliamps;           /* mean of 250 ms, less than 0 while the battery is used */
    uint32_t thermistor_ohms[3]; /* UINT32_MAX without one */
    uint8_t status, transistors;
    bool load; /* CHG is open and something pulls it up: a load, or a charger the wrong way round */
} bq769x0_reading;
int bq769x0_read(bq769x0 *chip, bq769x0_reading *out);

/* ALERT stays high until all bits are cleared, and the transistors open until they are shut again. */
int bq769x0_clear(bq769x0 *chip, uint8_t status);
int bq769x0_switch(bq769x0 *chip, bool charge, bool discharge);

/* Bit 0 for the lowest cell. HAL_ERANGE if two are beside each other in one set of five. */
int bq769x0_balance(bq769x0 *chip, uint16_t cells);

/* Off, with REGOUT, until TS1 is lifted. */
int bq769x0_ship(bq769x0 *chip);

#endif
