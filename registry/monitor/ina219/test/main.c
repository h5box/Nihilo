/* Says volts and microamperes five times a second. */
#include "board.h"
#include "hal.h"
#include "ina219_drv.h"

enum { MILLIOHMS = 560 };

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
    static const uint8_t RESET[] = {0x00};
    hal_uart_puts(BOARD_SERIAL, "reset");
    for (size_t i = 0; i < sizeof RESET; i++) {
        hal_uart_puts(BOARD_SERIAL, " ");
        say_register(RESET[i], 2);
    }
    hal_uart_puts(BOARD_SERIAL, "\n");
    int e = ina219_start(BOARD_BUS, BOARD_D_ADDRESS, INA219_160MV, 4);
    static const uint8_t SCALE[] = {0x05, 4096 >> 8, 4096 & 0xff};
    if (!e && hal_i2c_write(BOARD_BUS, BOARD_D_ADDRESS, SCALE, sizeof SCALE) < 0)
        e = -1;
    for (;;) {
        int32_t millivolts, microvolts;
        hal_sleep_ms(200);
        if (!e)
            e = ina219_read(BOARD_BUS, BOARD_D_ADDRESS, &millivolts, &microvolts);
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            continue;
        }
        say("mV=", millivolts);
        say(" uA=", microvolts * 1000 / MILLIOHMS);
        hal_uart_puts(BOARD_SERIAL, "\n");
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
