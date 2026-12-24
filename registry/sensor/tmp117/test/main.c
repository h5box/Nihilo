/* Says the temperature in tenths of a degree. */
#include "board.h"
#include "hal.h"
#include "tmp117_drv.h"

static void say(int32_t milli) {
    char text[16], *p = text + sizeof text;
    uint32_t tenths = ((uint32_t)(milli < 0 ? -milli : milli) + 50) / 100;
    *--p = 0;
    *--p = '\n';
    *--p = (char)('0' + tenths % 10);
    *--p = '.';
    tenths /= 10;
    do
        *--p = (char)('0' + tenths % 10);
    while (tenths /= 10);
    if (milli < 0)
        *--p = '-';
    hal_uart_puts(BOARD_SERIAL, "T=");
    hal_uart_puts(BOARD_SERIAL, p);
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    for (;;) {
        int32_t milli;
        if (tmp117_read(BOARD_BUS, BOARD_T_ADDRESS, &milli) == HAL_OK)
            say(milli);
        else
            hal_uart_puts(BOARD_SERIAL, "ERR\n");
        hal_sleep_ms(300);
    }
}
