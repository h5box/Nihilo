/* Says in tenths of a degree where the shaft stands, or what is wrong with that. */
#include "as5600_drv.h"
#include "board.h"

static void number(const char *name, int value) {
    char text[12];
    int at = sizeof text;
    unsigned left = value < 0 ? 0u - (unsigned)value : (unsigned)value;
    text[--at] = 0;
    text[--at] = '\n';
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (value < 0)
        text[--at] = '-';
    hal_uart_puts(BOARD_SERIAL, name);
    hal_uart_puts(BOARD_SERIAL, text + at);
}

#define ENCODER 0x36

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(AS5600_START_MS + 5);
    for (;;) {
        uint16_t steps;
        int magnet = as5600_check(BOARD_BUS, ENCODER);
        int e = magnet < 0 ? magnet : as5600_read(BOARD_BUS, ENCODER, &steps);
        if (e < 0) {
            number("gone ", e);
            hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
        } else if (magnet != AS5600_GOOD) {
            number("magnet ", magnet);
        } else {
            /* Whole steps of five degrees, for the error is one. */
            number("degrees ", ((int)steps * 360 / 4096 + 2) / 5 * 5 % 360);
        }
        hal_sleep_ms(10);
    }
}
