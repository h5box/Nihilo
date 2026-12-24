/* What every driver of an inertial sensor hands out, along the axes drawn on the chip. */
#ifndef IMU_SAMPLE_H
#define IMU_SAMPLE_H

#include <stdint.h>

typedef struct {
    int16_t milli_g[3];
    int32_t milli_dps[3]; /* thousandths of a degree a second */
} imu_sample;

#endif
