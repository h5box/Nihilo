/* Says which key of the remote control was pressed, and when it is let go. */
#include "board.h"
#include "hal.h"
#include "ir_nec.h"

static void number(uint32_t v) {
    char text[11], *at = text + sizeof text - 1;
    *at = 0;
    do
        *--at = (char)('0' + v % 10);
    while (v /= 10);
    hal_uart_puts(BOARD_SERIAL, at);
}

int main(void) {
    static ir_nec ir;
    uint32_t last = 0;
    bool down = false;
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pin_mode(BOARD_IR, HAL_IN);
    for (;;) {
        ir_key k;
        if (ir_nec_poll(&ir, BOARD_IR, &k)) {
            last = hal_millis();
            down = true;
            if (!k.held) {
                hal_uart_puts(BOARD_SERIAL, "key ");
                number(k.key);
                hal_uart_puts(BOARD_SERIAL, " of ");
                number(k.address);
                hal_uart_puts(BOARD_SERIAL, "\n");
            }
        }
        if (down && hal_millis() - last > 150) {
            down = false;
            hal_uart_puts(BOARD_SERIAL, "up\n");
        }
    }
}
