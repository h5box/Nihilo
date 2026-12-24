/* On both chips: greets with 100 and answers every frame with the same one under the next identifier. */
#include "board.h"
#include "mcp2515_drv.h"
#include "mcp2518fd_drv.h"

/* The other of the two modes of SPI: the clock rests high. Reads CANCTRL. */
static uint8_t with_a_high_clock(void) {
    uint8_t in = 0;
    const uint8_t out[3] = {0x03, 0x0f, 0};
    hal_pin_write(BOARD_ESCK, true);
    hal_pin_write(BOARD_ECS, false);
    for (int i = 0; i < 24; i++) {
        hal_pin_write(BOARD_ESCK, false);
        hal_pin_write(BOARD_ESI, out[i / 8] >> (7 - i % 8) & 1);
        in = (uint8_t)(in << 1 | hal_pin_read(BOARD_ESO));
        hal_pin_write(BOARD_ESCK, true);
    }
    hal_pin_write(BOARD_ECS, true);
    hal_pin_write(BOARD_ESCK, false);
    return in;
}

int main(void) {
    const mcp2518fd can = {BOARD_CS, BOARD_SCK, BOARD_SDI, BOARD_SDO};
    static mcp2518fd_frame f;
    mcp2515 classic = {BOARD_ECS, BOARD_ESCK, BOARD_ESI, BOARD_ESO, 0};
    static mcp2515_frame g;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pwm_set(BOARD_CLOCK, 4000000, 500);
    int e = mcp2518fd_start(&can, 4000000, 500000, 2000000);
    hal_uart_puts(BOARD_SERIAL, e ? "wrong\r\n" : "on the bus\r\n");
    int e2 = mcp2515_start(&classic, 16000000, 500000);
    if (!e2 && with_a_high_clock() != 0)
        e2 = HAL_EDATA;
    hal_uart_puts(BOARD_SERIAL, e2 ? "wrong too\r\n" : "both on the bus\r\n");
    f.id = g.id = 0x100;
    if (!e)
        e = mcp2518fd_send(&can, &f);
    if (!e2)
        e2 = mcp2515_send(&classic, &g);
    bool shown = false;
    while (!e && !e2) {
        if (mcp2515_receive(&classic, &g) == 0) {
            g.id++;
            e2 = mcp2515_send(&classic, &g);
            if (mcp2515_state(&classic) & MCP2515_LOST)
                hal_uart_puts(BOARD_SERIAL, "lost\r\n");
        }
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
