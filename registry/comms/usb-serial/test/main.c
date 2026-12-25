#include "board.h"
#include "hal.h"

int main(void) {
    char line[64];
    unsigned n = 0;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_sleep_ms(450);
    hal_uart_puts(BOARD_SERIAL, "a serial line\n");
    for (;;) {
        int c = hal_uart_get(BOARD_SERIAL);
        if (c < 0)
            continue;
        if (c != '\n' && n < sizeof line - 1) {
            line[n++] = (char)c;
            continue;
        }
        line[n] = 0;
        n = 0;
        hal_uart_puts(BOARD_SERIAL, "<");
        hal_uart_puts(BOARD_SERIAL, line);
        hal_uart_puts(BOARD_SERIAL, ">\n");
    }
}
