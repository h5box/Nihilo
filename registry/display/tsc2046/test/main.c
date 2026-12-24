/* Says what the finger does whenever that changes. */
#include "board.h"
#include "tsc2046_drv.h"

int main(void) {
    tsc2046 t;
    int32_t mv;
    int was = -1;
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pin_mode(BOARD_PEN, HAL_IN);
    while (tsc2046_init(&t, BOARD_CS, BOARD_DCLK, BOARD_DIN, BOARD_DOUT) != HAL_OK ||
           tsc2046_battery_mv(&t, &mv) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR\n");
        hal_sleep_ms(100);
    }
    hal_uart_puts(BOARD_SERIAL, mv > 4000 && mv < 5700 ? "5 V\n" : "supply?\n");
    for (;;) {
        tsc2046_touch r = {0};
        int e = HAL_OK;
        if (!hal_pin_read(BOARD_PEN))
            e = tsc2046_read(&t, &r);
        if (e != HAL_OK && e != HAL_ELATE)
            hal_uart_puts(BOARD_SERIAL, "ERR\n");
        int is = !r.pressed ? 0 : 1 | (r.x > 2048 ? 2 : 0) | (r.y > 2048 ? 4 : 0) | (r.contact < 5000 ? 8 : 0);
        if (e == HAL_OK && is != was && (is || was > 0)) {
            if (is) {
                hal_uart_puts(BOARD_SERIAL, is & 2 ? "right " : "left ");
                hal_uart_puts(BOARD_SERIAL, is & 4 ? "top " : "bottom ");
            }
            hal_uart_puts(BOARD_SERIAL, !is ? "up\n" : is & 8 ? "hard\n" : "softly\n");
        }
        if (e == HAL_OK)
            was = is;
        hal_sleep_ms(10);
    }
}
