/* arm_weight.h - the torque with which each joint holds up what hangs on it.
 *
 * One link after the other from a base that stands level; each hangs on the one before by a hinge. The numbers are
 * those of `link` and `joint` in the source of a machine. With this torque ahead a joint does not have to sag until its
 * spring bears the arm. What the hand carries is not in it. */
#ifndef ARM_WEIGHT_H
#define ARM_WEIGHT_H

enum { ARM_WEIGHT_MOST = 8 };

typedef struct {
    float x, y, z;
} arm_vector;

typedef struct {
    /* Where the joint stands on the link before, m, and how: where its own x, y and z point there, each 1 long. */
    arm_vector at, x, y, z;
    /* 0: about its x. 1: about its z. */
    int about_z;
    float kg;
    arm_vector centre; /* of the mass, in the frame of the link, m */
} arm_link;

/* Nm in the direction in which the angles, rad, grow. */
void arm_weight(const arm_link *link, int links, const float *angle, float *torque);

#endif
