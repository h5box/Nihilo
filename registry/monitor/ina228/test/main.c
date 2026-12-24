/* Says volts and microamperes and what has passed in a second, and once that there was an alert. */
#include "board.h"
#include "hal.h"
#include "ina228_drv.h"

/* 0.56 ohm; 130 mV are 232 mA. */
enum { MICROOHMS = 560000, ALERT_MICROVOLTS = 130000 };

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
    int e = ina228_start(BOARD_BUS, BOARD_D_ADDRESS, INA228_164MV, INA228_1052US, INA228_MEAN_16);
    if (!e)
        e = ina228_alert_above(BOARD_BUS, BOARD_D_ADDRESS, INA228_164MV, ALERT_MICROVOLTS);
    /* A step of 1 uA. */
    if (!e)
        e = ina228_scale(BOARD_BUS, BOARD_D_ADDRESS, INA228_164MV, 1000, MICROOHMS);
    for (;;) {
        int32_t microvolts, nanovolts;
        int64_t charge, energy;
        if (!e)
            e = ina228_clear_sums(BOARD_BUS, BOARD_D_ADDRESS, INA228_164MV);
        hal_sleep_ms(1000);
        if (!e)
            e = ina228_read_sums(BOARD_BUS, BOARD_D_ADDRESS, &charge, &energy);
        if (!e)
            e = ina228_read(BOARD_BUS, BOARD_D_ADDRESS, INA228_164MV, &microvolts, &nanovolts);
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            continue;
        }
        say("mV=", microvolts / 1000);
        say(" uA=", nanovolts / (MICROOHMS / 1000));
        say(" mAs=", (int32_t)(charge / 1000));
        say(" mWs=", (int32_t)(energy * 512 / 10000));
        hal_uart_puts(BOARD_SERIAL, "\n");
        if (ina228_alerted(BOARD_BUS, BOARD_D_ADDRESS) == 1)
            hal_uart_puts(BOARD_SERIAL, "ALERT\n");
    }
}
