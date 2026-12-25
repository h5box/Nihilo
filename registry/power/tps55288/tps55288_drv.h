/* Driver for the TI TPS55288 on any hal.h. The divider inside is used: 0.8 to 21.2 V in steps of 20 mV. */
#ifndef TPS55288_DRV_H
#define TPS55288_DRV_H

#include "hal.h"

/* Bits of `faults`. */
enum { TPS55288_SHORT = 0x80, TPS55288_CURRENT = 0x40, TPS55288_VOLTS = 0x20 };

typedef struct {
    uint8_t faults; /* since the last time; to look clears them and lets go of INT */
    bool boosts;    /* the input is below the output */
    bool both;      /* they are about the same */
} tps55288_state;

/* All return 0 or a negative HAL_E* code. The chip answers when its EN has been high for some hundred us. */

/* `mv` from 800 to 21200. The output goes there at 2.5 mV/us, and in 4 ms when it is switched on. */
int tps55288_set_volts(hal_i2c bus, uint16_t mv);

/* The most at the output, 50 to 6350 mA with 10 mohm between ISP and ISN. 0: no limit. */
int tps55288_set_amps(hal_i2c bus, uint16_t ma);

/* The cable: 0 to 7 tenths of a volt more at 5 A through 10 mohm. */
int tps55288_set_cable(hal_i2c bus, uint8_t tenths);

/* Off, the output empties itself. */
int tps55288_on(hal_i2c bus, bool on);

int tps55288_look(hal_i2c bus, tps55288_state *state);

#endif
