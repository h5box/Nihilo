#include "board.h"
#include "hal.h"

int main(void) {
    hal_pin_mode(BOARD_SWING, HAL_OUT);
    for (bool on = false;; on = !on) {
        hal_pin_write(BOARD_SWING, on);
        hal_delay_us(400);
    }
}
