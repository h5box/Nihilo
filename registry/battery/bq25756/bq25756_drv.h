/* Driver for the TI BQ25756 on any hal.h. */
#ifndef BQ25756_DRV_H
#define BQ25756_DRV_H

#include "hal.h"

/* All zero: what the resistors at the chip say. The chip rounds to steps of 50 mA, 20 mV and, for `full_mv`, 2 mV. */
typedef struct {
    uint16_t charge_ma;    /* 400 to 20000. The resistor at ICHG stays the upper limit */
    uint16_t precharge_ma; /* 250 to 10000, as long as the battery is low */
    uint16_t end_ma;       /* it is full with less, 250 to 10000 */
    uint16_t full_mv;      /* at FB, 1504 to 1566: the divider makes the volts of the battery of it */
    uint16_t input_mv;     /* takes no more than leaves this much at the input, 4200 to 65000 */
    uint16_t input_ma;     /* with 5 mohm between ACP and ACN, 400 to 20000 */
} bq25756_limits;

typedef enum {
    BQ25756_IDLE,
    BQ25756_TRICKLES,
    BQ25756_PRECHARGES,
    BQ25756_CHARGES,
    BQ25756_TAPERS, /* the voltage is reached, the current falls */
    BQ25756_TOPS_OFF = 6,
    BQ25756_FULL
} bq25756_charge;
typedef enum { BQ25756_FINE, BQ25756_WARM, BQ25756_COOL, BQ25756_COLD, BQ25756_HOT } bq25756_warmth;

/* Bits of `faults`. */
enum {
    BQ25756_FAULT_INPUT_LOW = 0x80,
    BQ25756_FAULT_INPUT_HIGH = 0x40,
    BQ25756_FAULT_CURRENT = 0x20, /* the battery got too much: a second of rest */
    BQ25756_FAULT_VOLTS = 0x10,   /* the battery stands too high */
    BQ25756_FAULT_HEAT = 0x08,
    BQ25756_FAULT_TIME = 0x04, /* not full after the time that the timer allows */
    BQ25756_FAULT_DRIVE = 0x02 /* no voltage for the gates; so it is without an input */
};

typedef struct {
    bq25756_charge charge;
    bq25756_warmth warmth;
    uint8_t faults; /* that last, and those since the last time */
    bool input;     /* there is one, and it is as it should be */
    bool limited;   /* the input gives all that it may */
    bool reverse;   /* the battery feeds the input */
    bool forgotten; /* nobody has talked to it for 40 s: it is back at its own values */
} bq25756_state;

typedef struct {
    int32_t input_ma; /* with 5 mohm between ACP and ACN; below 0 in reverse */
    int32_t battery_ma;
    uint32_t input_mv, battery_mv;
    uint16_t warmth_permille; /* of REGN at TS */
} bq25756_values;

/* All return 0 or a negative HAL_E* code, HAL_EDATA if something else answers. */

/* Says what the battery and the input bear, and lets it charge. */
int bq25756_start(hal_i2c bus, const bq25756_limits *limits);

/* Has to be called more often than every 40 s, or the chip forgets some of what it was told. */
int bq25756_feed(hal_i2c bus);

int bq25756_look(hal_i2c bus, bq25756_state *state);

/* Begins to measure; the values are there after 40 ms. */
int bq25756_measure(hal_i2c bus);
/* HAL_ENACK or another error, HAL_EDATA while it still measures. */
int bq25756_measured(hal_i2c bus, bq25756_values *values);

/* Stops the charge, or lets it go on. */
int bq25756_charge_on(hal_i2c bus, bool on);

/* Gives `mv` out at the input, 3300 to 65000, with at most `ma` (5 mohm). Ends when an input comes, or when the
 * voltage breaks down. `mv` of 0 ends it. */
int bq25756_reverse(hal_i2c bus, uint16_t mv, uint16_t ma);

#endif
