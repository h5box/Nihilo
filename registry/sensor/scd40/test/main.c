/* Says what the air is like, whenever there is something new. */
#include "board.h"
#include "hal.h"
#include "scd40_drv.h"

static void number(uint32_t v) {
    char text[11], *at = text + sizeof text - 1;
    *at = 0;
    do
        *--at = (char)('0' + v % 10);
    while (v /= 10);
    hal_uart_puts(BOARD_SERIAL, at);
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    int e = scd40_start(BOARD_BUS, BOARD_T_ADDRESS);
    for (;;) {
        scd40_sample air;
        if (e == HAL_OK)
            e = scd40_read(BOARD_BUS, BOARD_T_ADDRESS, &air);
        if (e == HAL_OK) {
            number(air.ppm);
            hal_uart_puts(BOARD_SERIAL, " ppm, ");
            number((uint32_t)(air.centi_celsius > 0 ? air.centi_celsius : 0) / 100);
            hal_uart_puts(BOARD_SERIAL, " C, ");
            number(air.centi_percent / 100);
            hal_uart_puts(BOARD_SERIAL, " %\n");
        } else if (e != SCD40_WAIT) {
            hal_uart_puts(BOARD_SERIAL, "ERR\n");
        }
        hal_sleep_ms(200);
        e = e < 0 ? scd40_start(BOARD_BUS, BOARD_T_ADDRESS) : HAL_OK;
    }
}
