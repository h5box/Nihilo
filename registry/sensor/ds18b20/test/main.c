/* Says the temperature once in a second. */
#include "board.h"
#include "ds18b20_drv.h"

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    for (;;) {
        int16_t c;
        if (ds18b20_read(BOARD_WIRE, NULL, &c) == HAL_OK)
            hal_uart_puts(BOARD_SERIAL, c < 0 ? "frost\n" : c < 4000 ? "mild\n" : "hot\n");
        else
            hal_uart_puts(BOARD_SERIAL, "ERR\n");
        hal_sleep_ms(200);
    }
}
