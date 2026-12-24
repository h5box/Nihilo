/* Says what the air is like, twice in a second. */
#include "bmp581_drv.h"
#include "board.h"
#include "hal.h"

static void number(uint32_t v) {
    char text[11], *at = text + sizeof text - 1;
    *at = 0;
    do
        *--at = (char)('0' + v % 10);
    while (v /= 10);
    hal_uart_puts(BOARD_SERIAL, at);
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    for (;;) {
        bmp581_air air;
        if (bmp581_read(BOARD_BUS, BOARD_T_ADDRESS, &air) == HAL_OK) {
            int32_t celsius = air.milli_celsius;
            if (celsius < 0)
                hal_uart_puts(BOARD_SERIAL, "-");
            number((uint32_t)(celsius < 0 ? -celsius : celsius) / 1000);
            hal_uart_puts(BOARD_SERIAL, " C, ");
            number(air.centi_pascals / 10000);
            hal_uart_puts(BOARD_SERIAL, " hPa\n");
        } else {
            hal_uart_puts(BOARD_SERIAL, "ERR\n");
        }
        hal_sleep_ms(400);
    }
}
