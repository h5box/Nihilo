#include "board.h"
#include "hal.h"
#include "lps22hh_drv.h"

static void fail(const char *msg) {
    hal_uart_puts(BOARD_SERIAL, msg);
    for (;;)
        hal_sleep_ms(20);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(2);

    /* Configure 100 Hz continuous ODR with INT_DRDY enabled. */
    if (lps22hh_init(BOARD_BUS, BOARD_BARO_ADDRESS, 6u, true) != HAL_OK)
        fail("ERR init\n");

    hal_sleep_ms(15);
    bool rdy = false;
    int32_t pa = 0;
    int16_t tc = 0;
    if (lps22hh_data_ready(BOARD_BUS, BOARD_BARO_ADDRESS, &rdy) != HAL_OK || !rdy || hal_pin_read(BOARD_DRDY) == 0)
        fail("ERR drdy1\n");
    if (lps22hh_read(BOARD_BUS, BOARD_BARO_ADDRESS, &pa, &tc) != HAL_OK)
        fail("ERR rd1\n");
    if (pa >= 101320 && pa <= 101330 && tc >= 2495 && tc <= 2505 && hal_pin_read(BOARD_DRDY) == 0)
        hal_uart_puts(BOARD_SERIAL, "sea=OK\n");
    else
        fail("ERR sea\n");

    /* Stimulus steps to 950.00 hPa / 40.50 C at 50 ms. */
    hal_sleep_ms(50);
    if (lps22hh_data_ready(BOARD_BUS, BOARD_BARO_ADDRESS, &rdy) != HAL_OK || !rdy || hal_pin_read(BOARD_DRDY) == 0)
        fail("ERR drdy2\n");
    if (lps22hh_read(BOARD_BUS, BOARD_BARO_ADDRESS, &pa, &tc) != HAL_OK)
        fail("ERR rd2\n");
    if (pa >= 94995 && pa <= 95005 && tc >= 4045 && tc <= 4055)
        hal_uart_puts(BOARD_SERIAL, "alt=OK\n");
    else
        fail("ERR alt\n");

    for (;;)
        hal_sleep_ms(20);
}
