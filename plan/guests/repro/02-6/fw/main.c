#include "board.h"
#include "hal.h"

int main(void) {
    hal_pin_mode(BOARD_EN, HAL_OUT);
    hal_pin_mode(BOARD_PH, HAL_OUT);
    hal_pin_mode(BOARD_SLP, HAL_OUT);
    hal_pin_write(BOARD_EN, false);
    hal_pin_write(BOARD_PH, false);
    hal_pin_write(BOARD_SLP, true); /* awake, braked idle (OUT1=OUT2=LOW, 0 A load) */
    for (;;)
        hal_idle();
}
