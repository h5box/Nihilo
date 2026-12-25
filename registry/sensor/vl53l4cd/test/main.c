/* Verifies VL53L4CD 16-bit I2C identification registers (DS13812 Table 8 p. 15) after tBOOT. */
#include "board.h"
#include "hal.h"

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
    hal_sleep_ms(5); /* Wait > 1.2 ms tBOOT */

    uint8_t reg[2] = {0x01u, 0x0fu};
    uint8_t id[2] = {0, 0};
    if (hal_i2c_write_read(BOARD_BUS, BOARD_TOF_ADDRESS, reg, 2, id, 2) != HAL_OK || id[0] != 0xebu || id[1] != 0xaau) {
        hal_uart_puts(BOARD_SERIAL, "ERR id\n");
    } else {
        put_u("id=", id[0]);
        put_u(" type=", id[1]);
        hal_uart_puts(BOARD_SERIAL, "\n");
    }

    for (;;)
        hal_sleep_ms(20);
}
