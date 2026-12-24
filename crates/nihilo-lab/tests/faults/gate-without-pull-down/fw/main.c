// A press opens the valve for half a second.
#include "board.h"
#include "button.h"
#include "hal.h"

int main(void) {
    hal_init();
    hal_pin_write(BOARD_OPEN, false);
    hal_pin_mode(BOARD_OPEN, HAL_OUT);
    static button_state go;
    button_init(&go, BOARD_GO, HAL_IN_PULLUP);
    hal_watchdog_start(200);
    uint32_t opened = 0;
    bool open = false;
    for (;;) {
        hal_watchdog_feed();
        if (button_pressed(&go) && !open) {
            open = true;
            opened = hal_millis();
        }
        if (open && hal_millis() - opened >= 500) {
            open = false;
        }
        hal_pin_write(BOARD_OPEN, open);
        hal_sleep_ms(2);
    }
}
