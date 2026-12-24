#include "board.h"
#include "hal.h"

/* Whatever the tip says goes on to the computer. */
int main(void) {
    hal_uart_init(BOARD_LINK, 115200);
    for (;;) {
        int byte = hal_uart_get(BOARD_LINK);
        if (byte < 0) {
            hal_idle();
            continue;
        }
        uint8_t one = (uint8_t)byte;
        hal_uart_write(BOARD_LINK, &one, 1);
    }
}
