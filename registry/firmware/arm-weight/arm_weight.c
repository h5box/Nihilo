#include "arm_weight.h"

#include "../foc/foc.h"

static const float GRAVITY = 9.80665f; /* m/s2 */

/* Three axes and a place, all seen from the base. */
typedef struct {
    arm_vector x, y, z, at;
} frame;

static arm_vector mix(float a, arm_vector u, float b, arm_vector v) {
    return (arm_vector){a * u.x + b * v.x, a * u.y + b * v.y, a * u.z + b * v.z};
}

static arm_vector turned(const frame *f, arm_vector v) {
    return mix(1, mix(v.x, f->x, v.y, f->y), v.z, f->z);
}

void arm_weight(const arm_link *link, int links, const float *angle, float *torque) {
    frame f = {{1, 0, 0}, {0, 1, 0}, {0, 0, 1}, {0, 0, 0}};
    arm_vector axis[ARM_WEIGHT_MOST], at[ARM_WEIGHT_MOST], moment[ARM_WEIGHT_MOST];
    for (int i = 0; i < links; i++) {
        const arm_link *l = &link[i];
        const foc_angle a = foc_sincos(foc_turn(angle[i]));
        const frame on = {turned(&f, l->x), turned(&f, l->y), turned(&f, l->z), mix(1, f.at, 1, turned(&f, l->at))};
        f = on;
        if (l->about_z) {
            f.x = mix(a.cos, on.x, a.sin, on.y);
            f.y = mix(a.cos, on.y, -a.sin, on.x);
        } else {
            f.y = mix(a.cos, on.y, a.sin, on.z);
            f.z = mix(a.cos, on.z, -a.sin, on.y);
        }
        axis[i] = l->about_z ? f.z : f.x;
        at[i] = f.at;
        moment[i] = mix(l->kg, mix(1, f.at, 1, turned(&f, l->centre)), 0, f.at);
    }
    /* What a joint carries is its own link and all behind it. */
    float kg = 0;
    arm_vector all = {0, 0, 0};
    for (int i = links - 1; i >= 0; i--) {
        kg += link[i].kg;
        all = mix(1, all, 1, moment[i]);
        const arm_vector arm = mix(1, all, -kg, at[i]);
        torque[i] = GRAVITY * (arm.y * axis[i].x - arm.x * axis[i].y);
    }
}
