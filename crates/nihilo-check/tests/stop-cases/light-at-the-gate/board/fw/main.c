#include "board.h"
#include "hal.h"

/* It never looks at the button. */
int main(void) {
    hal_pin_write(BOARD_ON, true);
    hal_pin_mode(BOARD_ON, HAL_OUT);
    for (;;) {
    }
}
