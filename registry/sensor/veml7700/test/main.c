/* Says what the sensor sees, in three steps of light. */
#include "board.h"
#include "hal.h"
#include "veml7700_drv.h"

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    for (;;) {
        uint32_t milli;
        const char *say = "ERR\n";
        if (veml7700_read(BOARD_BUS, BOARD_T_ADDRESS, &milli) == HAL_OK)
            say = milli < 30000 ? "dark\n" : milli < 5000000 ? "lit\n" : "sun\n";
        hal_uart_puts(BOARD_SERIAL, say);
        hal_sleep_ms(200);
    }
}
