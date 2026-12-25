/* Portable 2-wire driver for the TI ADS1232 24-bit bridge ADC on any hal.h. */
#ifndef ADS1232_DRV_H
#define ADS1232_DRV_H

#include "hal.h"

typedef struct {
    hal_pin sclk;
    hal_pin dout;
    hal_pin pdwn; /* optional reset/power-down pin, or HAL_NO_PIN if tied high */
} ads1232;

/* Configures SCLK low, DRDY/DOUT as input, and optionally pulses PDWN per SBAS350H Fig. 7-15. */
void ads1232_init(ads1232 *d, hal_pin sclk, hal_pin dout, hal_pin pdwn);

/* Returns true when DRDY/DOUT is low (new 24-bit conversion is ready to clock out). */
bool ads1232_ready(const ads1232 *d);

/* Waits up to timeout_ms for DRDY/DOUT low, clocks out the 24-bit signed two's complement
 * conversion result (+/-8388607 for +/-0.5*VREF/Gain), sends the 25th clock to force DRDY/DOUT
 * high, and optionally sends the 26th clock to trigger internal offset calibration.
 * Returns HAL_OK or HAL_ETIMEOUT. */
int ads1232_read(const ads1232 *d, uint32_t timeout_ms, bool calibrate, int32_t *out);

#endif
