/* A MAX31855 at any three pins. */
#ifndef MAX31855_DRV_H
#define MAX31855_DRV_H

#include "hal.h"

/* What HAL_EDATA is about. */
enum { MAX31855_OPEN = 1, MAX31855_TO_GROUND = 2, MAX31855_TO_SUPPLY = 4 };

typedef struct max31855_result {
    int32_t centi;     /* the far end, 1/100 of a degree Celsius */
    int32_t own_centi; /* the chip */
    uint8_t fault;
} max31855_result;

void max31855_init(hal_pin cs, hal_pin sck, hal_pin so);
/* The last result, ten in a second. Nothing is there for the first 200 ms after the supply has come.
 * HAL_EDATA: the wires have a fault, which `fault` names. HAL_ENACK: nobody sends anything that the
 * chip could have sent. */
int max31855_read(hal_pin cs, hal_pin sck, hal_pin so, max31855_result *r);

#endif
