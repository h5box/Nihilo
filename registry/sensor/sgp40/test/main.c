/* Says once in a second whether the air is worse than it was at the start. */
#include "board.h"
#include "hal.h"
#include "sgp40_drv.h"

int main(void) {
    uint16_t clean = 0, now;
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    for (int n = 0;; n++) {
        if (sgp40_read(BOARD_BUS, BOARD_T_ADDRESS, SGP40_CENTI_CELSIUS, SGP40_CENTI_PERCENT, &now) != HAL_OK) {
            hal_uart_puts(BOARD_SERIAL, "ERR\n");
        } else if (n == 1) { /* the first value is to be thrown away */
            clean = now;
            hal_uart_puts(BOARD_SERIAL, "READY\n");
        } else if (n > 1) { /* a doubling is 870 */
            hal_uart_puts(BOARD_SERIAL, now + 870 < clean ? "BAD\n" : "GOOD\n");
        }
        hal_sleep_ms(500);
    }
}
