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

/* The raw registers, for a driver hides what it does not use. */
static void say_register(uint8_t number, size_t bytes) {
    uint8_t in[3] = {0};
    if (hal_i2c_write_read(BOARD_BUS, BOARD_D_ADDRESS, &number, 1, in, bytes) < 0)
        hal_uart_puts(BOARD_SERIAL, " ERR");
    for (size_t i = 0; i < 2 * bytes; i++) {
        char digit[2] = {"0123456789abcdef"[in[i / 2] >> (i % 2 ? 0 : 4) & 15], 0};
        hal_uart_puts(BOARD_SERIAL, digit);
    }
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    static const uint8_t RESET[] = {0x00, 0x05, 0x06, 0x07, 0xfe, 0xff};
    hal_uart_puts(BOARD_SERIAL, "reset");
    for (size_t i = 0; i < sizeof RESET; i++) {
        hal_uart_puts(BOARD_SERIAL, " ");
        say_register(RESET[i], 2);
    }
    hal_uart_puts(BOARD_SERIAL, "\n");
    int e = ina226_start(BOARD_BUS, BOARD_D_ADDRESS, INA226_1100US, INA226_MEAN_16);
    if (!e)
        e = ina226_alert_above(BOARD_BUS, BOARD_D_ADDRESS, ALERT_NANOVOLTS);
    static const uint8_t SCALE[] = {0x05, 2048 >> 8, 2048 & 0xff};
    if (!e && hal_i2c_write(BOARD_BUS, BOARD_D_ADDRESS, SCALE, sizeof SCALE) < 0)
        e = -1;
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
        hal_uart_puts(BOARD_SERIAL, "raw");
        hal_uart_puts(BOARD_SERIAL, " 01=");
        say_register(0x01, 2);
        hal_uart_puts(BOARD_SERIAL, " 02=");
        say_register(0x02, 2);
        hal_uart_puts(BOARD_SERIAL, " 04=");
        say_register(0x04, 2);
        hal_uart_puts(BOARD_SERIAL, " 03=");
        say_register(0x03, 2);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
