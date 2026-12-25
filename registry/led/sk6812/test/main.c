#include "board.h"
#include "hal.h"
#include "sk6812.h"

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    static const sk6812_color colors[2] = {{255, 0, 0}, {0, 128, 255}};
    int err = sk6812_show(BOARD_STRIP, colors, 2, 255);
    if (err == HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "OK\r\n");
    else
        hal_uart_puts(BOARD_SERIAL, "ERR\r\n");
    for (;;)
        hal_sleep_ms(10);
}
