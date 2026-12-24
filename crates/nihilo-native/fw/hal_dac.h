/* hal_dac.h - an analog output.
 *
 * `mcu.dac(ref)` becomes BOARD_REF, made by HAL_DAC(pin, unit, channel).
 */
#ifndef HAL_DAC_H
#define HAL_DAC_H

#include "hal.h"
#ifndef HAL_HAS_DAC
#error "this chip has no analog output"
#endif

/* The counterpart of hal_adc_read(): 0 is ground and 65535 the reference of the converter, the
 * supply unless hal_mcu.h says otherwise, in steps as fine as the chip has. The first call switches
 * the output on. */
void hal_dac_write(hal_dac out, uint16_t value);

#endif
