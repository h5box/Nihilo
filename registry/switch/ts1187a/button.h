/* Driver for push buttons on any hal.h: every press counts once, however the contact bounces.
 * With `mcu.in(key) -- sw: Button -- GND` in the hardware source:
 *
 *     static button_state key;
 *     button_init(&key, BOARD_KEY, HAL_IN_PULLUP);
 *     for (;;) {
 *         if (button_pressed(&key))
 *             ...
 *     }
 *
 * Nothing goes on in the background. Ask every few milliseconds, best in the loop of main(),
 * because a press that is over between two calls goes unnoticed. */
#ifndef BUTTON_H
#define BUTTON_H

#include "hal.h"

/* One for every button; what is in it is for the driver. */
typedef struct {
    uint32_t changed; /* when the contact has done so last */
    uint32_t began;   /* the press that lasts */
    hal_pin pin;
    bool high;   /* the level of the pin with the contact closed */
    bool closed; /* the contact when it was looked at last */
    bool down;   /* the button, without the bouncing */
    bool news;   /* a press that nobody has asked for yet */
    bool stale;  /* down since before the start, and so no press */
} button_state;

/* `mode` is HAL_IN_PULLUP if the button connects the pin with ground, and HAL_IN_PULLDOWN if
 * with the supply. A button that is already down is none that somebody presses: something leans on it, it is
 * stuck, or the supply was gone for a moment while a finger was on it. It counts, and button_held() speaks of
 * it, only after the contact has been open for 20 ms. */
void button_init(button_state *b, hal_pin pin, hal_mode mode);

/* Right after button_init(): a button that is already down counts as a press. For one that stops something, and
 * for one that wakes a sleeping device up; never for one that lets something move or heat. */
void button_counts_start(button_state *b);

/* True once for every press, as soon as the contact has been closed for 20 ms. */
bool button_pressed(button_state *b);

/* For how many milliseconds the button has been down, and 0 if it is up. */
uint32_t button_held(button_state *b);

#endif
