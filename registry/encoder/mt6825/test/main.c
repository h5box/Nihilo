/* Tests mt6825_drv: 18-bit SPI Mode 3 burst reads with PC1/PC2 parity, angle tracking, and ERROR alarm. */
#include "board.h"
#include "mt6825_drv.h"

static void put_u(const char *tag, uint32_t v) {
    char buf[12];
    int i = 11;
    buf[i] = 0;
    do
        buf[--i] = (char)('0' + v % 10u);
    while (v /= 10u);
    hal_uart_puts(BOARD_SERIAL, tag);
    hal_uart_puts(BOARD_SERIAL, buf + i);
    hal_uart_puts(BOARD_SERIAL, "\n");
}

static uint32_t snap(uint32_t v, uint32_t target, uint32_t tol) {
    return (v + tol >= target && v <= target + tol) ? target : v;
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pin_mode(BOARD_ERR, HAL_IN);
    if (mt6825_init(BOARD_BUS, BOARD_BUS_CS, 1000000) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR init\n");
        for (;;)
            hal_sleep_ms(10);
    }

    mt6825_sample s = {0, 0};
    if (mt6825_read(BOARD_BUS, BOARD_BUS_CS, &s) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR a0\n");
    else {
        put_u("a0=", snap(s.angle, 65536, 64));
        if (s.status != 0 || hal_pin_read(BOARD_ERR))
            hal_uart_puts(BOARD_SERIAL, "ERR s0\n");
        else
            put_u("s0=", s.status);
    }

    while (hal_millis() < 65)
        hal_sleep_ms(5);
    if (mt6825_read(BOARD_BUS, BOARD_BUS_CS, &s) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR a1\n");
    else
        put_u("a1=", snap(s.angle, 163840, 64));

    while (hal_millis() < 125)
        hal_sleep_ms(5);
    if (mt6825_read(BOARD_BUS, BOARD_BUS_CS, &s) != HAL_OK || !(s.status & MT6825_STATUS_NO_MAG) ||
        !hal_pin_read(BOARD_ERR))
        hal_uart_puts(BOARD_SERIAL, "ERR nomag\n");
    else
        put_u("nomag=", 1);

    for (;;)
        hal_sleep_ms(20);
}
