#include "board.h"
#include "hal.h"
#include "i2c_memory_drv.h"
#include "tca9548a_drv.h"

static int choose(uint8_t channels) {
    return tca9548a_choose(BOARD_BUS, BOARD_SW_ADDRESS, channels);
}

static void keep(uint8_t channel, uint8_t what) {
    if (choose(channel) || i2c_memory_write(BOARD_BUS, 0x50, I2C_MEMORY_M24C02, 0, &what, 1))
        hal_uart_puts(BOARD_SERIAL, "no write ");
}

static void show(const char *name, uint8_t channel) {
    char got[3] = " \0";
    hal_uart_puts(BOARD_SERIAL, name);
    if (choose(channel) || i2c_memory_read(BOARD_BUS, 0x50, I2C_MEMORY_M24C02, 0, (uint8_t *)&got[1], 1))
        hal_uart_puts(BOARD_SERIAL, " nobody");
    else
        hal_uart_puts(BOARD_SERIAL, got);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(2);
    keep(0x01, 'A');
    keep(0x80, 'B');
    show("none", 0);
    show(" 0", 0x01);
    show(" 7", 0x80);
    /* Two pull the line at once, so of A and B the bits stay that both have. */
    show(" both", 0x81);
    hal_uart_puts(BOARD_SERIAL, "\n");
    for (;;)
        hal_sleep_ms(100);
}
