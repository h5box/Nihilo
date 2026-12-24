/* Driver for the Bosch Sensortec BNO055 over I2C, on any hal.h. */
#ifndef BNO055_DRV_H
#define BNO055_DRV_H

#include "hal.h"
#include "imu_sample.h"

/* What it fuses. NDOF finds north, IMU only knows how it has turned since the start but no magnet disturbs it. */
typedef enum { BNO055_IMU = 8, BNO055_NDOF = 12 } bno055_mode;

typedef struct {
    /* 1/16 of a degree. Heading 0 to 5759, clockwise from above; roll -90 to 90 degrees; pitch -180 to 180. */
    int16_t heading, roll, pitch;
    int16_t quaternion[4]; /* w, x, y, z; 16384 is 1 */
    int16_t milli_g[3];    /* without gravity */
} bno055_attitude;

/* Offsets and radii that a calibration has found: a program may keep them for the next start. */
typedef struct {
    uint8_t bytes[22];
} bno055_profile;

/* Waits up to a second until it answers and starts the fusion; `profile` may be 0. The first
 * attitude is there 50 ms later. Returns 0 or a negative HAL_E* code, HAL_EDATA if somebody else answers. */
int bno055_start(hal_i2c bus, uint8_t address, bno055_mode mode, const bno055_profile *profile);

/* `out` keeps what it had if one of these fails. */
int bno055_read_attitude(hal_i2c bus, uint8_t address, bno055_attitude *out);
int bno055_read(hal_i2c bus, uint8_t address, imu_sample *out);
/* Whole degrees Celsius on the chip. */
int bno055_read_temperature(hal_i2c bus, uint8_t address, int8_t *out);

/* Two bits each, 3 is the best: system 7..6, gyroscope 5..4, accelerometer 3..2, magnetometer 1..0. The attitude can
 * be trusted when those that the mode uses are at 3; section 3.11 of the datasheet says how to move the board. */
int bno055_calibration(hal_i2c bus, uint8_t address, uint8_t *out);

/* Stops the fusion for 50 ms to fetch what the calibration has found, then goes on in the same mode. */
int bno055_save(hal_i2c bus, uint8_t address, bno055_profile *out);

#endif
