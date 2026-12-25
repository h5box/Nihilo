#include "board.h"
#include "hal.h"
int main(void) {
    hal_uart_init(BOARD_S, 115200);
    uint32_t last = 0;
    for (;;) {
        uint32_t now = hal_millis();
        if (now - last >= 200u) { last = now; hal_uart_puts(BOARD_S, "ok\n"); }
        hal_idle();
    }
}
