/* What the lamp says about the air, from the carbon dioxide in it. */
#ifndef AIR_H
#define AIR_H

#include <stdbool.h>
#include <stdint.h>

typedef enum { AIR_UNKNOWN, AIR_GOOD, AIR_OPEN, AIR_BAD } air_level;

/* 1000 ppm is what GB/T 18883-2022 allows in a room for an hour; from some 1500 ppm on most people call the air
 * stuffy. Back to green only 200 ppm lower: ten times what the sensor scatters, so yellow and green do not take turns.
 */
#define PPM_OPEN 1000
#define PPM_GOOD_AGAIN 800
#define PPM_BAD 1500
#define PPM_OPEN_AGAIN 1300

/* The new level after `ppm` has been measured. */
air_level air_judge(air_level now, uint16_t ppm);

#endif
