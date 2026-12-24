#include "board.h"
#include "ds3231_drv.h"
#include "hal.h"

#define ADDRESS BOARD_U_ADDRESS

static void digits(char *to, uint32_t n, int count) {
    while (count--) {
        to[count] = (char)('0' + n % 10);
        n /= 10;
    }
}

static void say(const ds3231_time *t) {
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
    static const ds3231_time eve = {2026, 12, 31, 23, 59, 58, 4};
    ds3231_time t;
    uint8_t last = 60;
    int e;
    hal_init();
    hal_i2c_init(BOARD_BUS, 400000);
    hal_uart_init(BOARD_SERIAL, 115200);
    e = ds3231_get(BOARD_BUS, ADDRESS, &t);
    if (e == HAL_EDATA) {
        hal_uart_puts(BOARD_SERIAL, "never set\r\n");
        e = ds3231_set(BOARD_BUS, ADDRESS, &eve);
        if (!e)
            e = ds3231_alarm(BOARD_BUS, ADDRESS, 0, 0, 0);
    }
    hal_sleep_ms(200);
    if (!e) {
        int32_t warm = 0;
        char line[] = "00.00 C\r\n";
        e = ds3231_centidegrees(BOARD_BUS, ADDRESS, &warm);
        digits(line, (uint32_t)warm / 100, 2);
        digits(line + 3, (uint32_t)warm % 100, 2);
        hal_uart_puts(BOARD_SERIAL, line);
    }
    while (!e) {
        e = ds3231_get(BOARD_BUS, ADDRESS, &t);
        if (!e && t.second != last) {
            last = t.second;
            say(&t);
        }
        if (!e && !hal_pin_read(BOARD_ALARM)) {
            hal_uart_puts(BOARD_SERIAL, "alarm\r\n");
            e = ds3231_quiet(BOARD_BUS, ADDRESS);
        }
        hal_sleep_ms(50);
    }
    hal_uart_puts(BOARD_SERIAL, "no answer\r\n");
    for (;;)
        hal_sleep_ms(1000);
}
