#include "air.h"

air_level air_judge(air_level now, uint16_t ppm) {
    if (ppm >= PPM_BAD || (now == AIR_BAD && ppm >= PPM_OPEN_AGAIN))
        return AIR_BAD;
    if (ppm >= PPM_OPEN || (now >= AIR_OPEN && ppm >= PPM_GOOD_AGAIN))
        return AIR_OPEN;
    return AIR_GOOD;
}
