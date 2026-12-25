#include "board.h"
#include "hal.h"

int main(void) {
    hal_pin_write(BOARD_BEAT, true);
    hal_pin_mode(BOARD_BEAT, HAL_OUT);
    for (;;)
        hal_delay_us(5000);
}
