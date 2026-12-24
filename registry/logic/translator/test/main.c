/* Reads the sensor behind the translator every 50 ms and prints hundredths. */
#include "board.h"
#include "hal.h"
#include "sht40_drv.h"

/* board.h names the addresses of parts on the same wires only, not behind a translator. */
#define SENSOR 0x44

static void number(char name, int32_t value) {
    char text[16];
    int at = sizeof text;
    uint32_t left = value < 0 ? -(uint32_t)value : (uint32_t)value;
    text[--at] = 0;
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (value < 0)
        text[--at] = '-';
    text[--at] = '=';
    text[--at] = name;
    hal_uart_puts(BOARD_SERIAL, text + at);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(2);
    for (;;) {
        sht40_sample got;
        if (sht40_read(BOARD_BUS, SENSOR, &got)) {
            hal_uart_puts(BOARD_SERIAL, "ERR\n");
        } else {
            number('T', got.centi_celsius);
            hal_uart_puts(BOARD_SERIAL, " ");
            number('H', got.centi_percent);
            hal_uart_puts(BOARD_SERIAL, "\n");
        }
        hal_sleep_ms(50);
    }
}
