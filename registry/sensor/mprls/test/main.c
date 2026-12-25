/* Verifies mprls_drv pressure readout at 1 atm, 150 kPa, and saturation above 25 psi (172.4 kPa). */
#include "board.h"
#include "hal.h"
#include "mprls_drv.h"

static void put_u(const char *tag, uint32_t v) {
    char buf[12];
    int i = 11;
    buf[i] = 0;
    do
        buf[--i] = (char)('0' + v % 10u);
    while (v /= 10u);
    hal_uart_puts(BOARD_SERIAL, tag);
    hal_uart_puts(BOARD_SERIAL, buf + i);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(5); /* Wait > 1 ms startup time (Sec. 3.0 p. 12) */

    uint32_t pa = 0;
    if (mprls_read_pa(BOARD_BUS, MPRLS_ADDR, &pa, 0) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR r1\n");
        for (;;)
            hal_sleep_ms(20);
    }
    put_u("pa=", pa);
    hal_uart_puts(BOARD_SERIAL, "\n");

    hal_sleep_ms(40);
    if (mprls_read_pa(BOARD_BUS, MPRLS_ADDR, &pa, 0) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR r2\n");
        for (;;)
            hal_sleep_ms(20);
    }
    put_u("pa=", pa);
    hal_uart_puts(BOARD_SERIAL, "\n");

    hal_sleep_ms(40);
    int r = mprls_read_pa(BOARD_BUS, MPRLS_ADDR, &pa, 0);
    if (r == HAL_EDATA)
        hal_uart_puts(BOARD_SERIAL, "sat=1\n");
    else
        hal_uart_puts(BOARD_SERIAL, "ERR nosat\n");

    for (;;)
        hal_sleep_ms(20);
}
