#include "button.h"

enum { STEADY_MS = 20 }; /* contacts like this one bounce for up to 10 ms, see package.nhl */

void button_init(button_state *b, hal_pin pin, hal_mode mode) {
    hal_pin_mode(pin, mode);
    /* As if it had been down for ever, until it is seen open. */
    *b = (button_state){.pin = pin, .high = mode == HAL_IN_PULLDOWN, .closed = true, .down = true, .stale = true};
}

void button_counts_start(button_state *b) {
    b->closed = b->down = b->stale = false;
}

/* The button follows the contact when that has not changed for long enough. Of the milliseconds
 * that hal_millis() has counted the first may have been short. */
static void look(button_state *b) {
    uint32_t now = hal_millis();
    bool closed = hal_pin_read(b->pin) == b->high;
    if (closed != b->closed) {
        b->closed = closed;
        b->changed = now;
    }
    if (closed == b->down || now - b->changed <= STEADY_MS)
        return;
    b->down = closed;
    b->stale = false;
    if (closed) {
        b->began = b->changed;
        b->news = true;
    }
}

bool button_pressed(button_state *b) {
    look(b);
    bool news = b->news;
    b->news = false;
    return news;
}

uint32_t button_held(button_state *b) {
    look(b);
    return b->down && !b->stale ? hal_millis() - b->began : 0;
}
