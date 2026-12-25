#include "board.h"
#include "hal.h"

int main(void) {
    hal_pin_mode(BOARD_BEAT, HAL_OUT);
    for (;;) {
        hal_pin_write(BOARD_BEAT, true);
        hal_delay_us(10);
        hal_pin_write(BOARD_BEAT, false);
        hal_delay_us(90);
    }
}
