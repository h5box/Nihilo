#include "say.h"

/* What `pin` reads with one mode or level of the other, and then with another. */
static void both(const char *name, bool first, bool second) {
    say(name);
    say(first ? " 1" : " 0");
    say(second ? "1\n" : "0\n");
}
static bool seen(hal_pin pin) {
    hal_delay_us(100); /* the weak resistors charge the wire */
    return hal_pin_read(pin);
}

int main(void) {
    say_begin();
    hal_pin_mode(BOARD_RIGHT, HAL_IN);
    hal_pin_mode(BOARD_LEFT, HAL_OUT);
    hal_pin_write(BOARD_LEFT, true);
    bool one = seen(BOARD_RIGHT);
    hal_pin_write(BOARD_LEFT, false);
    both("driven", one, seen(BOARD_RIGHT));

    hal_pin_mode(BOARD_LEFT, HAL_IN);
    hal_pin_mode(BOARD_RIGHT, HAL_IN_PULLUP);
    one = seen(BOARD_LEFT);
    hal_pin_mode(BOARD_RIGHT, HAL_IN_PULLDOWN);
    both("pulled", one, seen(BOARD_LEFT));

    hal_pin_mode(BOARD_RIGHT, HAL_OUT);
    hal_pin_write(BOARD_RIGHT, true);
    one = seen(BOARD_LEFT);
    hal_pin_write(BOARD_RIGHT, false);
    both("back", one, seen(BOARD_LEFT));

    /* High is nothing at all, so the resistor of the other pin decides. */
    hal_pin_mode(BOARD_LEFT, HAL_IN_PULLUP);
    hal_pin_mode(BOARD_RIGHT, HAL_OUT_OPEN_DRAIN);
    hal_pin_write(BOARD_RIGHT, true);
    one = seen(BOARD_LEFT);
    hal_pin_write(BOARD_RIGHT, false);
    both("drain", one, seen(BOARD_LEFT));
    say("done\n");
    rest();
}
