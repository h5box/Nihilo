#include "kelvin.h"

/* Steps of 0.02 K, those of the sensor: up to 380 C the fourth power stays below 2^61. */
enum { STEPS_PER_KELVIN = 50, ZERO_CELSIUS_STEPS = 27315 / 2 };

static uint64_t fourth(uint32_t steps) {
    uint64_t square = (uint64_t)steps * steps;
    return square * square;
}

static uint32_t root(uint64_t x) {
    uint64_t result = 0;
    for (uint64_t bit = 1ull << 62; bit; bit >>= 2) {
        if (x >= result + bit) {
            x -= result + bit;
            result = (result >> 1) + bit;
        } else {
            result >>= 1;
        }
    }
    return (uint32_t)result;
}

int32_t bar_centi(int32_t seen_centi, int32_t own_centi, uint32_t black) {
    int32_t seen = seen_centi / 2 + ZERO_CELSIUS_STEPS, own = own_centi / 2 + ZERO_CELSIUS_STEPS;
    if (seen < 0)
        seen = 0;
    if (own < 0)
        own = 0;
    uint64_t signal = fourth((uint32_t)seen), rest = fourth((uint32_t)own), bar;
    /* signal = black * bar + (1 - black) * rest; first divided, so that nothing runs over */
    if (signal >= rest) {
        bar = rest + (signal - rest) / black * 1000;
    } else {
        uint64_t below = (rest - signal) / black * 1000;
        bar = below < rest ? rest - below : 0;
    }
    return ((int32_t)root(root(bar)) - ZERO_CELSIUS_STEPS) * 2;
}
