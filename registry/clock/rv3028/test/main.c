#include "board.h"
#include "hal.h"
#include "rv3028_drv.h"

#define ADDRESS BOARD_U_ADDRESS

static void digits(char *to, uint32_t n, int count) {
    while (count--) {
        to[count] = (char)('0' + n % 10);
        n /= 10;
    }
}

static void say(const rv3028_time *t, uint32_t seconds) {
    char line[] = "0000-00-00 00:00:00 0000000000\r\n";
    digits(line, t->year, 4);
    digits(line + 5, t->month, 2);
    digits(line + 8, t->date, 2);
    digits(line + 11, t->hour, 2);
    digits(line + 14, t->minute, 2);
    digits(line + 17, t->second, 2);
    digits(line + 20, seconds, 10);
    hal_uart_puts(BOARD_SERIAL, line);
}

static int first(void) {
    static const rv3028_time eve = {2026, 12, 31, 23, 59, 58, 4};
    int e = rv3028_set(BOARD_BUS, ADDRESS, &eve);
    if (!e)
        e = rv3028_set_unix(BOARD_BUS, ADDRESS, 1798761598);
    if (!e)
        e = rv3028_alarm(BOARD_BUS, ADDRESS, 0, 0);
    return e ? e : rv3028_watch(BOARD_BUS, ADDRESS, true);
}

int main(void) {
    rv3028_time t;
    uint8_t last = 60, what, count;
    int e;
    hal_init();
    hal_i2c_init(BOARD_BUS, 400000);
    hal_uart_init(BOARD_SERIAL, 115200);
    e = rv3028_start(BOARD_BUS, ADDRESS, 3000);
    if (!e)
        e = rv3028_get(BOARD_BUS, ADDRESS, &t);
    if (e == HAL_EDATA) {
        hal_uart_puts(BOARD_SERIAL, "never set\r\n");
        e = rv3028_configure(BOARD_BUS, ADDRESS, RV3028_1024HZ, RV3028_LEVEL);
        if (!e)
            e = first();
    }
    while (!e) {
        if (!hal_pin_read(BOARD_BELL)) {
            e = rv3028_event(BOARD_BUS, ADDRESS, &t, &count);
            if (!e)
                e = rv3028_quiet(BOARD_BUS, ADDRESS, &what);
            if (!e && what & RV3028_ALARM)
                hal_uart_puts(BOARD_SERIAL, "alarm\r\n");
            if (!e && what & RV3028_EVENT) {
                hal_uart_puts(BOARD_SERIAL, "event ");
                say(&t, count);
            }
        }
        if (!e)
            e = rv3028_get(BOARD_BUS, ADDRESS, &t);
        if (!e && t.second != last) {
            uint32_t seconds;
            last = t.second;
            e = rv3028_get_unix(BOARD_BUS, ADDRESS, &seconds);
            say(&t, seconds);
        }
        hal_sleep_ms(20);
    }
    hal_uart_puts(BOARD_SERIAL, "no answer\r\n");
    for (;;)
        hal_sleep_ms(1000);
}
