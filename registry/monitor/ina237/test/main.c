/* Says volts and microamperes five times a second, and once that there was an alert. */
#include "board.h"
#include "hal.h"
#include "ina237_drv.h"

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
    static const uint8_t RESET[] = {0x00, 0x01, 0x02, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x11, 0x3e};
    hal_uart_puts(BOARD_SERIAL, "reset");
    for (size_t i = 0; i < sizeof RESET; i++) {
        hal_uart_puts(BOARD_SERIAL, " ");
        say_register(RESET[i], 2);
    }
    hal_uart_puts(BOARD_SERIAL, "\n");
    int e = ina237_start(BOARD_BUS, BOARD_D_ADDRESS, INA237_164MV, INA237_1052US, INA237_MEAN_16);
    if (!e)
        e = ina237_alert_above(BOARD_BUS, BOARD_D_ADDRESS, INA237_164MV, ALERT_MICROVOLTS);
    static const uint8_t SCALE[] = {0x02, 4050 >> 8, 4050 & 0xff};
    if (!e && hal_i2c_write(BOARD_BUS, BOARD_D_ADDRESS, SCALE, sizeof SCALE) < 0)
        e = -1;
    for (;;) {
        int32_t microvolts, nanovolts;
        hal_sleep_ms(200);
        if (!e)
            e = ina237_read(BOARD_BUS, BOARD_D_ADDRESS, INA237_164MV, &microvolts, &nanovolts);
        if (e) {
            say("ERR ", e);
            hal_uart_puts(BOARD_SERIAL, "\n");
            continue;
        }
        say("mV=", microvolts / 1000);
        say(" uA=", nanovolts / (MICROOHMS / 1000));
        hal_uart_puts(BOARD_SERIAL, "\n");
        if (ina237_alerted(BOARD_BUS, BOARD_D_ADDRESS) == 1)
            hal_uart_puts(BOARD_SERIAL, "ALERT\n");
        hal_uart_puts(BOARD_SERIAL, "raw");
        hal_uart_puts(BOARD_SERIAL, " 04=");
        say_register(0x04, 2);
        hal_uart_puts(BOARD_SERIAL, " 05=");
        say_register(0x05, 2);
        hal_uart_puts(BOARD_SERIAL, " 06=");
        say_register(0x06, 2);
        hal_uart_puts(BOARD_SERIAL, " 07=");
        say_register(0x07, 2);
        hal_uart_puts(BOARD_SERIAL, " 08=");
        say_register(0x08, 3);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
