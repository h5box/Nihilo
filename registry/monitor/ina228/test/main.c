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
    static const uint8_t RESET[] = {0x00, 0x01, 0x02, 0x03, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x11, 0x3e, 0x3f};
    hal_uart_puts(BOARD_SERIAL, "reset");
    for (size_t i = 0; i < sizeof RESET; i++) {
        hal_uart_puts(BOARD_SERIAL, " ");
        say_register(RESET[i], 2);
    }
    hal_uart_puts(BOARD_SERIAL, "\n");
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
        hal_uart_puts(BOARD_SERIAL, "raw");
        hal_uart_puts(BOARD_SERIAL, " 02=");
        say_register(0x02, 2);
        hal_uart_puts(BOARD_SERIAL, " 04=");
        say_register(0x04, 3);
        hal_uart_puts(BOARD_SERIAL, " 05=");
        say_register(0x05, 3);
        hal_uart_puts(BOARD_SERIAL, " 06=");
        say_register(0x06, 2);
        hal_uart_puts(BOARD_SERIAL, " 07=");
        say_register(0x07, 3);
        hal_uart_puts(BOARD_SERIAL, " 08=");
        say_register(0x08, 3);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }
}
