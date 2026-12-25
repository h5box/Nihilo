/* As long as this loop turns, the 12 V are there. A real program does its work in it and stops here when it is lost. */
#include "board.h"
#include "hal.h"

int main(void) {
    bool high = false;
    hal_init();
    hal_pin_mode(BOARD_BEAT, HAL_OUT);
    for (;;) {
        high = !high;
        hal_pin_write(BOARD_BEAT, high);
        hal_sleep_ms(1);
    }
}
