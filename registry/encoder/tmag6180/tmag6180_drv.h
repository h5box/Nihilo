/* The angle of a TMAG6180 from what a converter reads of its outputs. Whole numbers only. */
#ifndef TMAG6180_DRV_H
#define TMAG6180_DRV_H

#include <stdbool.h>
#include <stdint.h>

/* Its outputs are there 85 us after its supply, at the latest. */
#define TMAG6180_START_US 85

/* The angle in 65536 steps for a turn, counter-clockwise seen from above the chip. `sine` is SIN_P less SIN_N and
 * `cosine` COS_P less COS_N, in any unit as long as it is the same one, up to 2^24. Of one output alone take off half
 * of the supply. Take off what a calibration has found first. `q0` and `q1` are the levels of its pins, read in the
 * same moment. */
uint16_t tmag6180_angle(int32_t sine, int32_t cosine, bool q0, bool q1);

#endif
