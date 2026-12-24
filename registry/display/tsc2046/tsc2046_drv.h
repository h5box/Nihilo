/* A TSC2046 at any four pins. It sleeps between two calls and shows a finger at PENIRQ. */
#ifndef TSC2046_DRV_H
#define TSC2046_DRV_H

#include "hal.h"
#include "spi_hand.h"

typedef struct tsc2046 {
    spi_hand wires;
} tsc2046;

typedef struct tsc2046_touch {
    bool pressed;
    /* 0 to 4095 from one end of the foil to the other; without a finger 0. The edges of what can be seen
     * lie some hundreds inside: every device has to learn its own corners. */
    uint16_t x, y;
    /* What the finger leaves between the foils, in 4096ths of the resistance of the foil X. It is fewer the
     * harder it presses. */
    uint32_t contact;
} tsc2046_touch;

/* HAL_ENACK: its diode does not answer with the voltage of a diode. */
int tsc2046_init(tsc2046 *t, hal_pin cs, hal_pin dclk, hal_pin din, hal_pin dout);
/* Takes about a millisecond. HAL_ELATE: the finger moved or was lifted meanwhile; try again. HAL_ENACK: no answer. */
int tsc2046_read(const tsc2046 *t, tsc2046_touch *r);
/* At VBAT, up to 6000, 3 % off at the most; and at AUX, up to 2500. Not with a reference of your own at VREF. */
int tsc2046_battery_mv(const tsc2046 *t, int32_t *mv);
int tsc2046_aux_mv(const tsc2046 *t, int32_t *mv);
/* 1/10 of a degree Celsius, in steps of 1.6 degrees, 2 off at the most. */
int tsc2046_decidegrees(const tsc2046 *t, int32_t *t10);

#endif
