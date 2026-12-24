/* Greets with 100 and answers every frame with the same one under the next identifier. */
#include "board.h"
#include "mcp2518fd_drv.h"

int main(void) {
    const mcp2518fd can = {BOARD_CS, BOARD_SCK, BOARD_SDI, BOARD_SDO};
    static mcp2518fd_frame f;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pwm_set(BOARD_CLOCK, 4000000, 500);
    int e = mcp2518fd_start(&can, 4000000, 500000, 2000000);
    hal_uart_puts(BOARD_SERIAL, e ? "wrong\r\n" : "on the bus\r\n");
    f.id = 0x100;
    if (!e)
        e = mcp2518fd_send(&can, &f);
    bool shown = false;
    while (!e) {
        if (mcp2518fd_receive(&can, &f) == 0) {
            f.id++;
            e = mcp2518fd_send(&can, &f);
        }
        if (!shown && mcp2518fd_state(&can) & (MCP2518FD_PASSIVE | MCP2518FD_OFF)) {
            shown = true;
            hal_uart_puts(BOARD_SERIAL, mcp2518fd_busy(&can) ? "alone\r\n" : "off\r\n");
        }
    }
    hal_uart_puts(BOARD_SERIAL, "stopped\r\n");
    for (;;)
        hal_sleep_ms(1000);
}
