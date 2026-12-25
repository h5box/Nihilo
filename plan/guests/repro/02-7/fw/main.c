#include "board.h"
#include "hal.h"

int main(void) {
    hal_pin_mode(BOARD_HEAT, HAL_OUT);
    hal_uart_init(BOARD_U, 115200);
    hal_watchdog_start(1000);
    for (;;) {
        hal_watchdog_feed();
        hal_pin_write(BOARD_HEAT, true);
        hal_uart_puts(BOARD_U, "OK\n");
        hal_delay_us(100000);
    }
}
