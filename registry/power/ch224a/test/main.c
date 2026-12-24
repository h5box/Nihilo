/* Says what the charger allows, and asks for 9 V after three seconds. */
#include "board.h"
#include "ch224a_drv.h"
#include "hal.h"

static void number(int32_t value) {
    char text[12], *p = text + sizeof text;
    *--p = 0;
    do
        *--p = (char)('0' + value % 10);
    while (value /= 10);
    hal_uart_puts(BOARD_SERIAL, p);
}

int main(void) {
    int32_t milliamps;
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(700);
    int e = ch224a_milliamps(BOARD_BUS, BOARD_U_ADDRESS, &milliamps);
    if (e) {
        hal_uart_puts(BOARD_SERIAL, "ERR\n");
    } else {
        hal_uart_puts(BOARD_SERIAL, "mA=");
        number(milliamps);
        hal_uart_puts(BOARD_SERIAL, "\n");
        hal_sleep_ms(2300);
        e = ch224a_ask(BOARD_BUS, BOARD_U_ADDRESS, 9);
        hal_uart_puts(BOARD_SERIAL, e ? "ERR\n" : "9 V\n");
    }
    for (;;)
        hal_sleep_ms(1000);
}
