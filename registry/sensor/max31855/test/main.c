/* Says how hot the far end is, about five times in a second. */
#include "board.h"
#include "max31855_drv.h"

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    max31855_init(BOARD_CS, BOARD_SCK, BOARD_SO);
    hal_sleep_ms(250);
    for (;;) {
        max31855_result r;
        int e = max31855_read(BOARD_CS, BOARD_SCK, BOARD_SO, &r);
        if (e == HAL_OK)
            hal_uart_puts(BOARD_SERIAL, r.centi < 0 ? "frost\n" : r.centi < 10000 ? "mild\n" : "hot\n");
        else
            hal_uart_puts(BOARD_SERIAL, e == HAL_EDATA && r.fault == MAX31855_OPEN ? "OPEN\n" : "ERR\n");
        hal_sleep_ms(200);
    }
}
