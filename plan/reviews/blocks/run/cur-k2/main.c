/* Says milliamperes and millivolts a hundred times a second. */
#include "board.h"
#include "hal.h"
#include "ina237_drv.h"

enum { MICROOHMS = 2000, ALERT_MICROVOLTS = 40600 };

static void say(const char *what, int32_t value) {
    char text[16];
    int at = sizeof text;
    uint32_t left = value < 0 ? -(uint32_t)value : (uint32_t)value;
    text[--at] = 0;
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (value < 0)
        text[--at] = '-';
    hal_uart_puts(BOARD_SERIAL, what);
    hal_uart_puts(BOARD_SERIAL, text + at);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    int e = ina237_start(BOARD_BUS, BOARD_X_CHIP_ADDRESS, INA237_41MV, INA237_150US, INA237_MEAN_16);
    if (!e)
        e = ina237_alert_above(BOARD_BUS, BOARD_X_CHIP_ADDRESS, INA237_41MV, ALERT_MICROVOLTS);
    for (;;) {
        int32_t microvolts, nanovolts;
        hal_sleep_ms(10);
        if (!e)
            e = ina237_read(BOARD_BUS, BOARD_X_CHIP_ADDRESS, INA237_41MV, &microvolts, &nanovolts);
        if (e) {
            hal_uart_puts(BOARD_SERIAL, "ERR\n");
            continue;
        }
        say("mA ", nanovolts / MICROOHMS);
        say(" mV ", microvolts / 1000);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
