/* Prints what the AS5600 tells, makes that place its zero, and then watches its magnet. */
#include "as5600_drv.h"
#include "board.h"

static void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

static void number(const char *name, int value) {
    char text[12];
    int at = sizeof text;
    unsigned left = value < 0 ? 0u - (unsigned)value : (unsigned)value;
    text[--at] = 0;
    text[--at] = ' ';
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (value < 0)
        text[--at] = '-';
    say(name);
    say(text + at);
}

static int angle(void) {
    uint16_t steps;
    int e = as5600_read(BOARD_BUS, BOARD_E_ADDRESS, &steps);
    return e ? e : steps;
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(AS5600_START_MS + 1);
    number("check ", as5600_check(BOARD_BUS, BOARD_E_ADDRESS));
    number("angle ", angle());
    as5600_zero(BOARD_BUS, BOARD_E_ADDRESS);
    number("zero ", angle());
    for (;;) {
        number("magnet ", as5600_check(BOARD_BUS, BOARD_E_ADDRESS));
        hal_sleep_ms(10);
    }
}
