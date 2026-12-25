#include "board.h"
#include "hal.h"
#include "rv3028_drv.h"

int main(void) {
    hal_init();
    hal_i2c_init(BOARD_BUS, 400000);
    hal_uart_init(BOARD_SERIAL, 115200);
    int e = rv3028_start(BOARD_BUS, BOARD_U_ADDRESS, 500);
    if (!e)
        e = rv3028_configure(BOARD_BUS, BOARD_U_ADDRESS, RV3028_1024HZ, RV3028_LEVEL);
    if (!e)
        e = rv3028_configure(BOARD_BUS, BOARD_U_ADDRESS, RV3028_1HZ, RV3028_LEVEL);
    hal_uart_puts(BOARD_SERIAL, e ? "err\r\n" : "done\r\n");
    for (;;)
        hal_sleep_ms(100);
}
