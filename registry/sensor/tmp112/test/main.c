/* Says what the sensor sees, in three steps of temperature. */
#include "board.h"
#include "hal.h"
#include "tmp112_drv.h"

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    for (;;) {
        int32_t milli;
        const char *say = "ERR\n";
        if (tmp112_read(BOARD_BUS, BOARD_T_ADDRESS, &milli) == HAL_OK)
            say = milli < 10000 ? "cold\n" : milli < 30000 ? "warm\n" : "hot\n";
        hal_uart_puts(BOARD_SERIAL, say);
        hal_sleep_ms(200);
    }
}
