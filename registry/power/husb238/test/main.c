/* Says what has been agreed and what there would be at 20 V, and asks for that after three seconds. */
#include "board.h"
#include "hal.h"
#include "husb238_drv.h"

static void number(int32_t value) {
    char text[12], *p = text + sizeof text;
    *--p = 0;
    do
        *--p = (char)('0' + value % 10);
    while (value /= 10);
    hal_uart_puts(BOARD_SERIAL, p);
}

static void pair(int volts, int32_t milliamps) {
    number(volts);
    hal_uart_puts(BOARD_SERIAL, " V ");
    number(milliamps);
    hal_uart_puts(BOARD_SERIAL, " mA");
}

int main(void) {
    int volts;
    int32_t milliamps, more;
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(700);
    int e = husb238_contract(BOARD_BUS, BOARD_U_ADDRESS, &volts, &milliamps);
    if (!e)
        e = husb238_offer(BOARD_BUS, BOARD_U_ADDRESS, 20, &more);
    if (!e) {
        hal_uart_puts(BOARD_SERIAL, "has ");
        pair(volts, milliamps);
        hal_uart_puts(BOARD_SERIAL, ", ");
        pair(20, more);
        hal_uart_puts(BOARD_SERIAL, "\n");
        hal_sleep_ms(2300);
        e = husb238_ask(BOARD_BUS, BOARD_U_ADDRESS, 20);
    }
    hal_uart_puts(BOARD_SERIAL, e ? "ERR\n" : "20 V\n");
    for (;;)
        hal_sleep_ms(1000);
}
