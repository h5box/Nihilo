#include "board.h"
#include "hal.h"

/* Says every byte that comes, one higher. */
int main(void) {
    hal_init();
    hal_uart_init(BOARD_LINE, 115200);
    hal_uart_puts(BOARD_LINE, "ready\n");
    for (;;) {
        int byte = hal_uart_get(BOARD_LINE);
        if (byte >= 0) {
            uint8_t next = (uint8_t)(byte + 1);
            hal_uart_write(BOARD_LINE, &next, 1);
        }
    }
}
