/* Says once a second how full the cell is, and why ALRT fell. */
#include "board.h"
#include "hal.h"
#include "max17048_drv.h"

static const max17048_limits LIMITS = {.low_percent = 20, .least_mv = 3100, .most_mv = 4240};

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
    hal_pin_mode(BOARD_ALERT, HAL_IN);
    int e = HAL_EDATA;
    for (;;) {
        max17048_reading now;
        hal_sleep_ms(1000);
        if (!e)
            e = max17048_read(BOARD_BUS, BOARD_U_ADDRESS, &now);
        if (e || now.fresh) {
            e = max17048_setup(BOARD_BUS, BOARD_U_ADDRESS, &LIMITS);
            hal_uart_puts(BOARD_SERIAL, e ? "ERR\n" : "setup\n");
            continue;
        }
        say("% ", now.percent_256 >> 8);
        say(" mV ", now.millivolts);
        say(" rate ", now.rate / 1000);
        hal_uart_puts(BOARD_SERIAL, "\n");
        if (!hal_pin_read(BOARD_ALERT)) {
            unsigned why = 0;
            e = max17048_alert(BOARD_BUS, BOARD_U_ADDRESS, &why);
            hal_uart_puts(BOARD_SERIAL, why & MAX17048_LOW ? "low\n" : why & MAX17048_UNDER ? "under\n" : "over\n");
        }
    }
}
