/* A picture on either side, sleep, and the other one turned. */
#include "board.h"
#include "epaper.h"

int main(void) {
    epaper e = {.bus = BOARD_BUS, .cs = BOARD_BUS_CS, .dc = BOARD_DC, .reset = BOARD_RESET, .busy = BOARD_BUSY};
    e.wide = true;
    hal_uart_init(BOARD_SERIAL, 115200);
    for (;;) {
        if (epaper_init(&e) != HAL_OK)
            hal_uart_puts(BOARD_SERIAL, "ERR init\n");
        epaper_text(&e, 8, 8, 4, "21.5" EPAPER_DEGREE "C");
        epaper_text(&e, 8, 64, 2, e.wide ? "wide" : "tall");
        epaper_fill(&e, 0, 112, 100, 8, true);
        hal_uart_puts(BOARD_SERIAL, "drawn\n");
        epaper_show(&e);
        if (epaper_wait(&e) != HAL_OK)
            hal_uart_puts(BOARD_SERIAL, "ERR wait\n");
        epaper_sleep(&e);
        hal_uart_puts(BOARD_SERIAL, "asleep\n");
        hal_sleep_ms(500);
        e.wide = !e.wide;
    }
}
