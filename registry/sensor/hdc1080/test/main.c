/* Verifies HDC1080 IDs, conversion-time NACK behavior, and two sequential 14-bit T+RH readings. */
#include "board.h"
#include "hal.h"
#include "hdc1080_drv.h"

static void fail(const char *msg) {
    hal_uart_puts(BOARD_SERIAL, msg);
    for (;;)
        hal_sleep_ms(20);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    /* Wait past 15 ms tSTART startup window. */
    hal_sleep_ms(16);

    if (hdc1080_init(BOARD_BUS, BOARD_HUM_ADDRESS) != HAL_OK)
        fail("ERR init\n");

    int16_t tc = 0;
    uint16_t rh = 0u;
    if (hdc1080_read(BOARD_BUS, BOARD_HUM_ADDRESS, &tc, &rh) != HAL_OK)
        fail("ERR rd1\n");
    if (tc >= 2495 && tc <= 2505 && rh >= 4990u && rh <= 5010u)
        hal_uart_puts(BOARD_SERIAL, "m1=OK\n");
    else
        fail("ERR m1\n");

    /* Wait past 55 ms stimulus transition to 35.5 C / 75 %RH. */
    hal_sleep_ms(30);
    if (hdc1080_read(BOARD_BUS, BOARD_HUM_ADDRESS, &tc, &rh) != HAL_OK)
        fail("ERR rd2\n");
    if (tc >= 3545 && tc <= 3555 && rh >= 7490u && rh <= 7510u)
        hal_uart_puts(BOARD_SERIAL, "m2=OK\n");
    else
        fail("ERR m2\n");

    for (;;)
        hal_sleep_ms(20);
}
