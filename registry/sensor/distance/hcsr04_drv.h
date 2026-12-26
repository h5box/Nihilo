/* Driver for the ultrasonic module HC-SR04 on two pins of any hal.h. ECHO gives 5 V. */
#ifndef HCSR04_DRV_H
#define HCSR04_DRV_H

#include "hal.h"

/* Makes TRIG an output that is low, and ECHO an input. Once, before the first measurement. */
void hcsr04_init(hal_pin trig, hal_pin echo);

/* One measurement, in millimetres, for air of `celsius` degrees: 10 K more make it 2 % farther. The core is busy as
 * long as the sound is under way, 24 ms at the most. An interrupt that takes 10 us may make the result 2 mm wrong.
 * Leave 60 ms from one call to the next, or it hears what the last one sent.
 *
 * 0, or HAL_ERANGE: nothing within 4 m; HAL_ENACK: the module does not answer; HAL_EBUS: ECHO was high already, for a
 * measurement still goes on. Then *mm keeps what it had. */
int hcsr04_read(hal_pin trig, hal_pin echo, int celsius, uint16_t *mm);

#endif
