/* Says how warm what it looks at is, in three steps. */
#include "board.h"
#include "hal.h"
#include "mlx90614_drv.h"

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(300);
    for (;;) {
        int32_t surface, own;
        const char *say = "ERR\n";
        if (mlx90614_read(BOARD_BUS, BOARD_T_ADDRESS, &surface, &own) == HAL_OK)
            say = surface < 4500 ? "cold\n" : surface < 10000 ? "warm\n" : "HOT\n";
        hal_uart_puts(BOARD_SERIAL, say);
        hal_sleep_ms(200);
    }
}
