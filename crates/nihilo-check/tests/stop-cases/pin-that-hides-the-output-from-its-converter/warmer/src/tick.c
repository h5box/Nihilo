#include "board.h"
#include "hal.h"

int main(void) {
    hal_pin_write(BOARD_BOOST, 0);
    hal_pin_mode(BOARD_BOOST, HAL_OUT);
    while (1)
        hal_delay_us(2000);
}
