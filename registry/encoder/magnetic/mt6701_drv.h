/* Driver for the MagnTek MT6701 over its SSI, three wires, on any pins of any hal.h: for a place that is read some
 * hundred times a second. MODE is high or open. */
#ifndef MT6701_DRV_H
#define MT6701_DRV_H

#include "hal.h"

enum {
    MT6701_GOOD,
    MT6701_NOTHING, /* no frame: a wire is off or on ground, or the chip has no supply */
    MT6701_DAMAGED, /* the CRC does not fit */
    MT6701_MAGNET,  /* its field is too weak or too strong, or it turns too fast */
};

/* It answers 32 ms after it has got its supply. */
#define MT6701_START_MS 32
/* What `steps` has before the first reading. */
#define MT6701_UNKNOWN 8192

void mt6701_init(hal_pin select, hal_pin clock, hal_pin data);
/* The angle in 16384 steps for a turn, 0 to 16383. `steps` keeps what it had if that fails. A frame of zeros alone is
 * what a clock that does not arrive may look like: it is a place only if `steps` was less than a degree beside it, so
 * somebody whose shaft stands within a 16384th of a turn when the supply comes gets MT6701_NOTHING. */
int mt6701_read(hal_pin select, hal_pin clock, hal_pin data, uint16_t *steps);

#endif
