/* Decodes 38 kHz NEC frames received by an Everlight IRM-3638T and reports key events on UART. */
#include "board.h"
#include "hal.h"
#include "ir_nec.h"

static void put_u32(uint32_t v) {
    char buf[11], *p = buf + sizeof buf - 1;
    *p = 0;
    do
        *--p = (char)('0' + v % 10);
    while (v /= 10);
    hal_uart_puts(BOARD_SERIAL, p);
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
                put_u32(k.key);
                hal_uart_puts(BOARD_SERIAL, " addr ");
                put_u32(k.address);
                hal_uart_puts(BOARD_SERIAL, "\n");
            }
        }
        if (down && hal_millis() - last > 150) {
            down = false;
            hal_uart_puts(BOARD_SERIAL, "up\n");
        }
    }
}
