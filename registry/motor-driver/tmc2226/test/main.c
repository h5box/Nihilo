/* Verifies tmc2226_drv single-wire UART read/write and step counter progression on TMC2226. */
#include "board.h"
#include "tmc2226_drv.h"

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

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pin_mode(BOARD_ENN, HAL_OUT);
    hal_pin_mode(BOARD_STEP, HAL_OUT);
    hal_pin_mode(BOARD_DIR, HAL_OUT);
    hal_pin_mode(BOARD_DIAG, HAL_IN);
    hal_pin_write(BOARD_ENN, true);
    hal_pin_write(BOARD_STEP, false);
    hal_pin_write(BOARD_DIR, false);

    if (tmc2226_init(BOARD_WIRE, 115200) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR init\n");
        for (;;)
            hal_sleep_ms(10);
    }
    hal_sleep_ms(5);

    uint32_t ioin = 0;
    if (tmc2226_read(BOARD_WIRE, 1, TMC2226_REG_IOIN, &ioin) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR ioin\n");
    } else {
        put_u("ver=", ioin >> 24);
    }

    /* Enable UART current scaling (GCONF bit 6 = pdn_disable) and set IRUN=16, IHOLD=8. */
    if (tmc2226_write(BOARD_WIRE, 1, TMC2226_REG_GCONF, 0x00000040u) != HAL_OK ||
        tmc2226_set_current(BOARD_WIRE, 1, 16, 8, 2) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR wr\n");
    }
    hal_sleep_ms(2);
    uint32_t ifcnt = 0;
    if (tmc2226_read(BOARD_WIRE, 1, TMC2226_REG_IFCNT, &ifcnt) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR ifcnt\n");
    else
        put_u("ifcnt=", ifcnt & 0xffu);

    uint32_t m0 = 0, m1 = 0;
    (void)tmc2226_read(BOARD_WIRE, 1, TMC2226_REG_MSCNT, &m0);
    hal_pin_write(BOARD_ENN, false);
    for (int i = 0; i < 8; i++) {
        hal_pin_write(BOARD_STEP, true);
        hal_delay_us(200);
        hal_pin_write(BOARD_STEP, false);
        hal_delay_us(200);
    }
    hal_sleep_ms(2);
    if (tmc2226_read(BOARD_WIRE, 1, TMC2226_REG_MSCNT, &m1) != HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "ERR mscnt\n");
    else
        put_u("moved=", m1 != m0 ? 1u : 0u);

    for (;;)
        hal_sleep_ms(20);
}
