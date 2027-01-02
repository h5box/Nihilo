#include "lights.h"

#include "board.h"
#include "hal.h"

/* Three flashes within a second, and no faster: more a second are not for everybody's eyes (WCAG 2.2, 2.3.1). */
enum { LIGHTS = 5, ALARM_MS = 170, ALARM_STEPS = 6, BLINK_MS = 500 };

static const hal_pin pins[LIGHTS] = {BOARD_L1, BOARD_L2, BOARD_L3, BOARD_L4, BOARD_L5};
static uint8_t shown, blinks;
static uint32_t blinks_since, alarm_since;
static bool alarmed;

void lights_init(void) {
    for (int i = 0; i < LIGHTS; i++) {
        hal_pin_write(pins[i], false);
        hal_pin_mode(pins[i], HAL_OUT);
    }
}

void lights_show(uint8_t steady, uint8_t blinking) {
    /* Whatever is new shines for half a second first, and a level is not read wrong. */
    if (blinking != blinks || steady != shown)
        blinks_since = hal_millis();
    shown = steady;
    blinks = blinking;
}

void lights_alarm(void) {
    if (alarmed)
        return;
    alarmed = true;
    alarm_since = hal_millis();
}

bool lights_alarming(void) {
    return alarmed;
}

void lights_work(void) {
    uint32_t now = hal_millis(), step = (now - alarm_since) / ALARM_MS;
    if (alarmed && step >= ALARM_STEPS)
        alarmed = false;
    /* It begins dark, so that it looks the same whatever was on. */
    bool dark = (now - blinks_since) / BLINK_MS % 2;
    for (uint8_t i = 0; i < LIGHTS; i++) {
        bool on = i < shown;
        if (i + 1 == blinks)
            on = !dark;
        hal_pin_write(pins[i], alarmed ? step % 2 : on);
    }
}
