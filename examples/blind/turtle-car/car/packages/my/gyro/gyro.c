/* The model of imu/six-axis with the car around it: `my/desk` says on the shaft how fast the car turns to the left,
 * as a torque in place of rad/s, and which way is up, as a moment of inertia of 2 + cos(tilt). Nothing turns. */
#include "nh_model.h"

static double felt(nh_part *p, int index);
#define nh_stimulus felt
#include "imu/six-axis/lsm6ds3.c"
#undef nh_stimulus

static double felt(nh_part *p, int index) {
    double value = nh_stimulus(p, index);
    nh_shaft_load car = nh_on_shaft(p, PIN_BODY);
    if (car.inertia <= 0)
        return value; /* nobody tells anything: the bench of the factory */
    if (index == STIM_GYRO_Z)
        return (value + car.torque * 57.29577951308232) * (1 + 0.01 * nh_stimulus(p, STIM_SCALE));
    const double up = car.inertia - 2;
    if (index == STIM_ACCEL_Z)
        return value * up;
    if (index == STIM_ACCEL_X)
        return value + sqrt(fmax(0, 1 - up * up));
    return value;
}
