/* Driver for the Chipsea CS1237 on any hal.h, with SCLK at an `out` and DRDY/DOUT at an `in` of the
 * controller. */
#ifndef CS1237_DRV_H
#define CS1237_DRV_H

#include "hal.h"

/* Results a second and gain, as the register has them. */
typedef enum { CS1237_10_SPS = 0x00, CS1237_40_SPS = 0x10, CS1237_640_SPS = 0x20, CS1237_1280_SPS = 0x30 } cs1237_rate;
typedef enum { CS1237_X1 = 0x00, CS1237_X2 = 0x04, CS1237_X64 = 0x08, CS1237_X128 = 0x0c } cs1237_gain;

typedef struct {
    hal_pin sclk, dout;
} cs1237;

/* It starts with a gain of 128, 10 results a second and the reference at REFOUT. */
void cs1237_init(cs1237 *c, hal_pin sclk, hal_pin dout);

/* Whether there is a result. */
bool cs1237_ready(const cs1237 *c);

/* Takes the result, +-8388607 for half of the reference divided by the gain. A new one spoils what
 * is read when it comes: call this in time, it takes some 0.2 ms. HAL_EBUS if there is none;
 * HAL_ELATE if an interrupt held a pulse up for so long that the chip has switched itself off: it
 * starts again and keeps its settings. */
int cs1237_read(cs1237 *c, int32_t *out);

/* Sets rate and gain and reads them back, which waits for two results and loses them. HAL_ETIMEOUT if
 * none comes, HAL_ELATE as above, HAL_EDATA if the chip answers with something else. */
int cs1237_set(cs1237 *c, cs1237_rate rate, cs1237_gain gain);

#endif
