#include "hcsr04_drv.h"

#define PULSE_US 12
#define ANSWER_US 5000
/* 4 m and back at 0 C are 24.1 ms. */
#define FARTHEST_US 24200

void hcsr04_init(hal_pin trig, hal_pin echo) {
    hal_pin_write(trig, false);
    hal_pin_mode(trig, HAL_OUT);
    hal_pin_mode(echo, HAL_IN);
}

/* Waits until the pin has the level, and says when that was seen; false if it takes longer than `most`. Both edges of
 * ECHO are seen late by the same way through here, so that the time between them is right in the mean. */
static bool comes(hal_pin pin, bool level, uint32_t since, uint32_t most, uint32_t *when) {
    bool there;
    do {
        there = hal_pin_read(pin) == level;
        *when = hal_micros();
    } while (!there && *when - since < most);
    return there;
}

int hcsr04_read(hal_pin trig, hal_pin echo, int celsius, uint16_t *mm) {
    if (hal_pin_read(echo))
        return HAL_EBUS;
    hal_pin_write(trig, true);
    hal_delay_us(PULSE_US);
    hal_pin_write(trig, false);
    uint32_t rises, falls;
    if (!comes(echo, true, hal_micros(), ANSWER_US, &rises))
        return HAL_ENACK;
    if (!comes(echo, false, rises, FARTHEST_US, &falls))
        return HAL_ERANGE;
    uint32_t us = falls - rises;
    /* The sound makes 331.3 m/s at 0 C and 0.6 more for each degree, and goes the way twice. */
    *mm = (uint16_t)((us * (uint32_t)(3313 + 6 * celsius) + 10000) / 20000);
    return HAL_OK;
}
