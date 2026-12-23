/* Says how warm it is, five times a second. */
#include "board.h"
#include "hal.h"
#include "sht40_drv.h"

static void say_degrees(int32_t c) {
    char text[4] = {(char)('0' + c / 10 % 10), (char)('0' + c % 10), '\n', 0};
    hal_uart_puts(BOARD_SERIAL, "T=");
    hal_uart_puts(BOARD_SERIAL, text);
}

int main(void) {
    hal_pin_mode(BOARD_STATUS, HAL_OUT);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, BOARD_NAME " " BOARD_VERSION "\n");
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    for (bool on = true;; on = !on) {
        sht40_sample s;
        hal_pin_write(BOARD_STATUS, on);
        if (sht40_read(BOARD_BUS, BOARD_ENV_ADDRESS, &s) == HAL_OK)
            say_degrees(s.centi_celsius / 100);
        else
            hal_uart_puts(BOARD_SERIAL, "ERR\n");
        hal_sleep_ms(200);
    }
}
