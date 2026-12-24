/* Says volts and microamperes five times a second, and once that there was an alert. */
#include "board.h"
#include "hal.h"
#include "ina226_drv.h"

/* 0.56 ohm; 50 mV are 89 mA. */
enum { MICROOHMS = 560000, ALERT_NANOVOLTS = 50000000 };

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
    int e = ina226_start(BOARD_BUS, BOARD_D_ADDRESS, INA226_1100US, INA226_MEAN_16);
    if (!e)
        e = ina226_alert_above(BOARD_BUS, BOARD_D_ADDRESS, ALERT_NANOVOLTS);
    for (;;) {
        int32_t millivolts, nanovolts;
        hal_sleep_ms(200);
        if (!e)
            e = ina226_read(BOARD_BUS, BOARD_D_ADDRESS, &millivolts, &nanovolts);
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            continue;
        }
        say("mV=", millivolts);
        say(" uA=", nanovolts / (MICROOHMS / 1000));
        hal_uart_puts(BOARD_SERIAL, "\n");
        if (ina226_alerted(BOARD_BUS, BOARD_D_ADDRESS) == 1)
            hal_uart_puts(BOARD_SERIAL, "ALERT\n");
        if (ina226_guards(BOARD_BUS, BOARD_D_ADDRESS, ALERT_NANOVOLTS) != 1 ||
            ina226_guards(BOARD_BUS, BOARD_D_ADDRESS, ALERT_NANOVOLTS / 2) != 0)
            hal_uart_puts(BOARD_SERIAL, "FORGOTTEN\n");
    }
}
