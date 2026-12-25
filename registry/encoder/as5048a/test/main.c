/* Tests as5048a_drv: reads 14-bit SPI Mode 1 angle, checks DIAAGC, sets zero offset, checks weak/strong field. */
#include "as5048a_drv.h"
#include "board.h"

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

static uint16_t snap(uint16_t v, uint16_t target, uint16_t tol) {
    return (v + tol >= target && v <= target + tol) ? target : v;
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    if (as5048a_init(BOARD_BUS, BOARD_BUS_CS, 1000000) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR init\n");
        for (;;)
            hal_sleep_ms(10);
    }

    uint16_t a0 = 0;
    if (as5048a_read_angle(BOARD_BUS, BOARD_BUS_CS, &a0) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR a0\n");
    else
        put_u("a0=", snap(a0, 12288, 24));

    uint16_t diag = 0;
    if (as5048a_read_reg(BOARD_BUS, BOARD_BUS_CS, AS5048A_REG_DIAAGC, &diag) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR d0\n");
    else
        put_u("d0=", diag & 0x0f00u);

    if (as5048a_set_zero(BOARD_BUS, BOARD_BUS_CS, 4096) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR zero\n");
    uint16_t a1 = 0;
    if (as5048a_read_angle(BOARD_BUS, BOARD_BUS_CS, &a1) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR a1\n");
    else
        put_u("a1=", snap(a1, 8192, 24));

    while (hal_millis() < 80)
        hal_sleep_ms(5);
    if (as5048a_read_reg(BOARD_BUS, BOARD_BUS_CS, AS5048A_REG_DIAAGC, &diag) != HAL_OK ||
        !(diag & AS5048A_DIAG_COMP_HIGH))
        hal_uart_puts(BOARD_SERIAL, "ERR weak\n");
    else
        put_u("weak=", 1);

    while (hal_millis() < 135)
        hal_sleep_ms(5);
    if (as5048a_read_reg(BOARD_BUS, BOARD_BUS_CS, AS5048A_REG_DIAAGC, &diag) != HAL_OK ||
        !(diag & AS5048A_DIAG_COMP_LOW))
        hal_uart_puts(BOARD_SERIAL, "ERR strong\n");
    else
        put_u("strong=", 1);

    for (;;)
        hal_sleep_ms(20);
}
