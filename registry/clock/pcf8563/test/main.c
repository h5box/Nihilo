#include "board.h"
#include "hal.h"
#include "pcf8563_drv.h"

#define ADDRESS BOARD_U_ADDRESS

static void digits(char *to, uint32_t n, int count) {
    while (count--) {
        to[count] = (char)('0' + n % 10);
        n /= 10;
    }
}

static void say(const pcf8563_time *t) {
    char line[] = "0000-00-00 00:00:00\r\n";
    digits(line, t->year, 4);
    digits(line + 5, t->month, 2);
    digits(line + 8, t->date, 2);
    digits(line + 11, t->hour, 2);
    digits(line + 14, t->minute, 2);
    digits(line + 17, t->second, 2);
    hal_uart_puts(BOARD_SERIAL, line);
}

int main(void) {
    static const pcf8563_time eve = {2028, 2, 28, 23, 59, 58, 1};
    pcf8563_time t;
    uint8_t last = 60, who;
    int e;
    hal_init();
    hal_i2c_init(BOARD_BUS, 400000);
    hal_uart_init(BOARD_SERIAL, 115200);
    e = pcf8563_start(BOARD_BUS, ADDRESS, 2000);
    if (!e)
        e = pcf8563_get(BOARD_BUS, ADDRESS, &t);
    if (e == HAL_EDATA) {
        hal_uart_puts(BOARD_SERIAL, "never set\r\n");
        e = pcf8563_set(BOARD_BUS, ADDRESS, &eve);
        if (!e)
            e = pcf8563_alarm(BOARD_BUS, ADDRESS, 0, 0);
        if (!e)
            e = pcf8563_every(BOARD_BUS, ADDRESS, 2);
    }
    while (!e) {
        e = pcf8563_get(BOARD_BUS, ADDRESS, &t);
        if (!e && t.second != last) {
            last = t.second;
            say(&t);
        }
        if (!e && !hal_pin_read(BOARD_BELL)) {
            e = pcf8563_quiet(BOARD_BUS, ADDRESS, &who);
            if (who & 1)
                hal_uart_puts(BOARD_SERIAL, "alarm\r\n");
            if (who & 2)
                hal_uart_puts(BOARD_SERIAL, "timer\r\n");
        }
        hal_sleep_ms(50);
    }
    hal_uart_puts(BOARD_SERIAL, "no answer\r\n");
    for (;;)
        hal_sleep_ms(1000);
}
