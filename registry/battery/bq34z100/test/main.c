/* Tells the gauge about its battery, then says once a second what is left. */
#include "board.h"
#include "bq34z100_drv.h"
#include "hal.h"

static const bq34z100_pack PACK = {.capacity_mah = 500, .cells = 4, .divider_mv = 19182, .shunt_microohms = 10000};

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
    int e = bq34z100_setup(BOARD_BUS, BOARD_D_ADDRESS, &PACK);
    for (;;) {
        bq34z100_reading now;
        hal_sleep_ms(1000);
        if (!e)
            e = bq34z100_read(BOARD_BUS, BOARD_D_ADDRESS, &now);
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            continue;
        }
        say("% ", now.percent);
        say(" mAh ", now.remaining_mah);
        say(" of ", now.full_mah);
        say(" mV ", now.millivolts);
        say(" mA ", now.milliamps);
        say(" dC ", now.decidegrees);
        say(" min ", now.minutes_left);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
