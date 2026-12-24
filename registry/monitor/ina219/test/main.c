/* Says volts and microamperes five times a second. */
#include "board.h"
#include "hal.h"
#include "ina219_drv.h"

enum { MILLIOHMS = 560 };

static void say(const char *what, int32_t value) {
    char text[16], *p = text + sizeof text;
    uint32_t rest = (uint32_t)(value < 0 ? -value : value);
    *--p = 0;
    do
        *--p = (char)('0' + rest % 10);
    while (rest /= 10);
    if (value < 0)
        *--p = '-';
    hal_uart_puts(BOARD_SERIAL, what);
    hal_uart_puts(BOARD_SERIAL, p);
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    int e = ina219_start(BOARD_BUS, BOARD_D_ADDRESS, INA219_160MV, 4);
    for (;;) {
        int32_t millivolts, microvolts;
        hal_sleep_ms(200);
        if (!e)
            e = ina219_read(BOARD_BUS, BOARD_D_ADDRESS, &millivolts, &microvolts);
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            continue;
        }
        say("mV=", millivolts);
        say(" uA=", microvolts * 1000 / MILLIOHMS);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
