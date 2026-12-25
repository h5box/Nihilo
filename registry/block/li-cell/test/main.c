/* Tells the gauge about its cell, then says once a second what is in it. */
#include "board.h"
#include "bq34z100_drv.h"
#include "hal.h"

static const bq34z100_pack CELL = {.capacity_mah = 2000, .cells = 1, .divider_mv = 5000, .shunt_microohms = 10000};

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
    hal_sleep_ms(300);
    int e = bq34z100_setup(BOARD_BUS, BQ34Z100_ADDRESS, &CELL);
    for (;;) {
        bq34z100_reading now;
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
            e = bq34z100_setup(BOARD_BUS, BQ34Z100_ADDRESS, &CELL);
        }
        hal_sleep_ms(1000);
        if (!e)
            e = bq34z100_read(BOARD_BUS, BQ34Z100_ADDRESS, &now);
        if (e)
            continue;
        say("% ", now.percent);
        say(" mV ", now.millivolts);
        say(" dA ", (now.milliamps + (now.milliamps < 0 ? -50 : 50)) / 100);
        say(" dC ", now.decidegrees);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
