/* Says volts and microvolts of three channels five times a second, and which has been over its limit. */
#include "board.h"
#include "hal.h"
#include "ina3221_drv.h"

/* 80 mA through 0.56 ohm. */
enum { CRITICAL_MICROVOLTS = 44800 };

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

/* The raw registers, for a driver hides what it does not use. */
static void say_register(uint8_t number) {
    uint8_t in[2] = {0};
    hal_uart_puts(BOARD_SERIAL, hal_i2c_write_read(BOARD_BUS, BOARD_D_ADDRESS, &number, 1, in, 2) < 0 ? " ERR" : " ");
    for (size_t i = 0; i < 4; i++) {
        char digit[2] = {"0123456789abcdef"[in[i / 2] >> (i % 2 ? 0 : 4) & 15], 0};
        hal_uart_puts(BOARD_SERIAL, digit);
    }
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(120); /* the chip looks after the order of the rails until its configuration is written */
    static const uint8_t RESET[] = {0x00, 0x07, 0x0c, 0x0e, 0x0f, 0x10, 0x11, 0xfe, 0xff};
    hal_uart_puts(BOARD_SERIAL, "reset");
    for (size_t i = 0; i < sizeof RESET; i++)
        say_register(RESET[i]);
    hal_uart_puts(BOARD_SERIAL, "\n");
    int e = ina3221_start(BOARD_BUS, BOARD_D_ADDRESS, 7, INA3221_1100US, INA3221_MEAN_4);
    if (!e)
        e = ina3221_critical_above(BOARD_BUS, BOARD_D_ADDRESS, 1, CRITICAL_MICROVOLTS);
    if (!e)
        e = ina3221_rails_valid(BOARD_BUS, BOARD_D_ADDRESS, 11000, 10000);
    for (;;) {
        hal_sleep_ms(200);
        for (unsigned channel = 1; channel <= 3 && !e; channel++) {
            int32_t millivolts, microvolts;
            e = ina3221_read(BOARD_BUS, BOARD_D_ADDRESS, channel, &millivolts, &microvolts);
            say("", (int32_t)channel);
            say(" mV=", millivolts);
            say(" uV=", microvolts);
            hal_uart_puts(BOARD_SERIAL, "\n");
        }
        int alerts = e ? e : ina3221_alerts(BOARD_BUS, BOARD_D_ADDRESS);
        if (alerts) {
            say(alerts < 0 ? "ERR " : "ALERT ", alerts);
            hal_uart_puts(BOARD_SERIAL, "\n");
        }
    }
}
