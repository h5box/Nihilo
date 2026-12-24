/* The button switches the light. */
#include "board.h"
#include "hal.h"

int main(void) {
    hal_pin_mode(BOARD_LIGHT, HAL_OUT);
    hal_pin_mode(BOARD_KEY, HAL_IN_PULLUP);
    bool on = false, was_down = false;
    for (;;) {
        bool down = !hal_pin_read(BOARD_KEY);
        if (down && !was_down)
            hal_pin_write(BOARD_LIGHT, on = !on);
        was_down = down;
        hal_sleep_ms(20);
    }
}
