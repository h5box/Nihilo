/* Driver for the TI BQ25895 on any hal.h. */
#ifndef BQ25895_DRV_H
#define BQ25895_DRV_H

#include "hal.h"

/* What the cell takes. The chip rounds down to steps of 64 mA and 16 mV. */
typedef struct {
    uint16_t charge_ma;    /* up to 5056 */
    uint16_t precharge_ma; /* below 3 V, 64 to 1024 */
    uint16_t end_ma;       /* it is full with less, 64 to 1024 */
    uint16_t full_mv;      /* 3840 to 4608 */
} bq25895_cell;

typedef enum {
    BQ25895_NO_INPUT,
    BQ25895_COMPUTER,           /* 500 mA */
    BQ25895_CHARGING_PORT,      /* 1.5 A */
    BQ25895_CHARGER,            /* 3.25 A */
    BQ25895_RAISED,             /* gives more than 5 V when it is asked to */
    BQ25895_UNKNOWN,            /* 500 mA */
    BQ25895_CHARGER_OF_ITS_OWN, /* 1 to 2.4 A */
    BQ25895_BOOSTS              /* 5 V out of the cell */
} bq25895_input;
typedef enum { BQ25895_IDLE, BQ25895_PRECHARGES, BQ25895_CHARGES, BQ25895_FULL } bq25895_charge;

/* Bits of `faults`. */
enum {
    BQ25895_FAULT_WATCHDOG = 0x80, /* nobody has talked to it for 40 s: it is back at its own values */
    BQ25895_FAULT_BOOST = 0x40,    /* too much taken from the 5 V, or the cell is too low */
    BQ25895_FAULT_CHARGE = 0x30,   /* 0x10: the input, 0x20: too hot, 0x30: it took too long */
    BQ25895_FAULT_CELL = 0x08,     /* its voltage is too high */
    BQ25895_FAULT_WARMTH = 0x07    /* 1, 5: the cell is too cold, 2, 6: too warm */
};

typedef struct {
    bq25895_input input;
    bq25895_charge charge;
    uint8_t faults; /* since the last time, and those that last */
    uint16_t input_limit_ma;
    bool limited; /* the input gives all that it may: the cell gets less than it could */
} bq25895_state;

typedef struct {
    uint16_t input_mv, system_mv, cell_mv, charge_ma;
    uint16_t warmth_permille; /* of REGN at TS */
} bq25895_values;

/* All return 0 or a negative HAL_E* code, HAL_EDATA if something else answers. */

/* Says what the cell takes and lets the chip charge. */
int bq25895_start(hal_i2c bus, const bq25895_cell *cell);

/* Has to be called more often than every 40 s, or the chip forgets what it was told. */
int bq25895_feed(hal_i2c bus);

int bq25895_look(hal_i2c bus, bq25895_state *state);

/* Overrides what the chip has found out about the charger, 100 to 3250 mA. It does so again whenever one is
 * plugged in. The resistor at ILIM stays the upper limit. */
int bq25895_input_limit(hal_i2c bus, uint16_t ma);

/* Begins to measure; the values are there after a second at most. */
int bq25895_measure(hal_i2c bus);
/* HAL_ENACK or another error, HAL_EDATA while it still measures. */
int bq25895_measured(hal_i2c bus, bq25895_values *values);

/* 5 V out of the cell into VBUS, while the pin OTG is high and no charger is there. */
int bq25895_boost(hal_i2c bus, bool on);

/* Cuts the cell off from everything, for storage or for good. A charger or two seconds of a key at QON bring
 * the device back. */
int bq25895_ship(hal_i2c bus);

#endif
