/* Portable I2C/SMBus driver for Microchip EMC2301 PWM fan controller (DS20006532A). */
#ifndef EMC2301_DRV_H
#define EMC2301_DRV_H

#include "hal.h"

#define EMC2301_ADDRESS 0x2Fu
#define EMC2301_PRODUCT_ID 0x37u
#define EMC2301_MFR_ID 0x5Du
#define EMC2301_REV_ID 0x80u

/* Verifies Product/Manufacturer/Revision IDs (0x37/0x5D/0x80), configures PWM output mode
 * (push_pull true = push-pull, false = open-drain), and enables Fan 1 stall alert on ALERT. */
int emc2301_init(hal_i2c bus, uint8_t address, bool push_pull, bool enable_alert);

/* Sets direct PWM duty cycle (0 = 0%, 255 = 100%) in Fan 1 Setting register (0x30). */
int emc2301_set_duty(hal_i2c bus, uint8_t address, uint8_t duty);

/* Reads atomic 13-bit tachometer count (0x3E then 0x3F) and converts to RPM per Eq. 4-3 (p. 17).
 * Outputs 0 RPM when the fan is stalled or tachometer count saturates (>= 0x1FE0). */
int emc2301_read_rpm(hal_i2c bus, uint8_t address, uint32_t *rpm);

/* Reads Fan Stall Status register (0x25) bit 0 (F1STL). */
int emc2301_is_stalled(hal_i2c bus, uint8_t address, bool *stalled);

#endif
