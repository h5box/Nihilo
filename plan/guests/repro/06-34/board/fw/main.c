#include "board.h"
#include "hal.h"

int main(void) {
    hal_uart_init(BOARD_LINK, 115200);
    hal_pin_mode(BOARD_PULL, HAL_OUT);
    hal_pin_write(BOARD_PULL, false);
    for (;;) {
        hal_sleep_ms(20);
        hal_uart_puts(BOARD_LINK, "ok\n");
    }
}
