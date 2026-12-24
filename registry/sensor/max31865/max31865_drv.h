/* A MAX31865 at any four pins, for one measurement at a time. */
#ifndef MAX31865_DRV_H
#define MAX31865_DRV_H

#include "hal.h"
#include "spi_hand.h"

/* What HAL_EDATA is about: the bits of the register for faults. */
enum {
    MAX31865_ABOVE = 0x80, /* the sensor has more ohms than the reference: it is open */
    MAX31865_BELOW = 0x40, /* it has none: it is shorted */
    MAX31865_OPEN = 0x20,
    MAX31865_REFERENCE_LOW = 0x10,
    MAX31865_INPUT_LOW = 0x08, /* one of the wires touches ground */
    MAX31865_VOLTAGE = 0x04    /* a wire is above the supply or below ground */
};

typedef struct max31865 {
    spi_hand wires;
    bool three_wires, hz50;
} max31865;

/* HAL_ENACK: what is written does not come back. */
int max31865_init(max31865 *m, hal_pin cs, hal_pin sclk, hal_pin sdi, hal_pin sdo, bool three_wires, bool hz50);
/* Takes 80 ms, most of it asleep: 12 for the capacitors at the inputs, up to 1 uF with 400 ohm. The result is
 * the resistance of the sensor in 32768ths of the reference. With HAL_EDATA `*fault` says why it is worth
 * nothing. HAL_ETIMEOUT: no result has come. */
int max31865_read(const max31865 *m, uint16_t *ratio, uint8_t *fault);
/* Looks for wires that are open or touch ground, which takes 12 ms more. */
int max31865_look(const max31865 *m, uint8_t *fault);
/* Of a PT100 with 400 ohm, of a PT1000 with 4 kohm: 1/100 of a degree Celsius, 0.05 off at the most from -200 to
 * 850 C. */
int32_t max31865_centidegrees(uint16_t ratio);

#endif
