#include "board.h"
#include "hal.h"

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    uint32_t next = 0;
    for (;;) {
        uint32_t now = hal_millis();
        if ((int32_t)(now - next) >= 0) {
            next = now + 250;
            hal_uart_puts(BOARD_SERIAL, "ok\n");
        }
        hal_idle();
    }
}
