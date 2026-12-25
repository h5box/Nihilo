/* Driver for the FUSB302B as a sink: a device that asks a USB-C charger for a voltage, on any hal.h.
 * It speaks USB Power Delivery, revision 2.0, and chooses among the fixed voltages a charger offers. */
#ifndef FUSB302B_DRV_H
#define FUSB302B_DRV_H

#include "hal.h"

#define FUSB302B_OFFERS 7

typedef struct fusb302b_offer {
    int32_t millivolts, milliamps;
} fusb302b_offer;

typedef struct fusb302b {
    hal_i2c bus;
    uint8_t address;
    /* To read: what the charger offers, and what is agreed; 0 as long as nothing is. Until then the
     * device may take what `basic` says at 5 V, 500, 1500 or 3000 mA, 0 while nothing is plugged in. */
    uint8_t count;
    fusb302b_offer offers[FUSB302B_OFFERS]; /* one that is not a fixed voltage has 0 V */
    fusb302b_offer contract;
    int32_t basic;
    /* The driver's own. */
    fusb302b_offer wanted, next;
    uint8_t phase, id, wire;
    uint32_t since;
} fusb302b;

/* What fusb302b_run() has to tell. */
enum {
    FUSB302B_NOTHING = 0,
    FUSB302B_ATTACHED = 1, /* `basic` is known */
    FUSB302B_DETACHED = 2,
    FUSB302B_AGREED = 3,  /* VBUS is at the voltage of `contract` */
    FUSB302B_REFUSED = 4, /* the old contract stands */
    FUSB302B_RESET = 5    /* the charger takes VBUS away and begins again */
};

/* All return a negative HAL_E* code if the bus fails. */

/* HAL_EDATA if something else answers. Until fusb302b_want() is called 5 V are asked for. */
int fusb302b_open(fusb302b *d, hal_i2c bus, uint8_t address);

/* To be called every 5 ms or oftener: a charger waits 24 ms for an answer. Sooner than that
 * there is something to do only when INT_N is low. Returns one of the above. */
int fusb302b_run(fusb302b *d);

/* The highest voltage up to `millivolts` that comes with `milliamps` is asked for, now and from every
 * charger to come; if there is none, 5 V. The device has to bear the voltage. */
int fusb302b_want(fusb302b *d, int32_t millivolts, int32_t milliamps);

#endif
