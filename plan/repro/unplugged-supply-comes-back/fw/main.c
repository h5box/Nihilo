#include "board.h"
#include "hal.h"

int main(void) {
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_pin_write(BOARD_LAMP, true);
    for (;;)
        hal_sleep_ms(100);
}
