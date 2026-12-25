/* Verifies vcnl4040_drv Device ID, Table 14 80 ms ALS integration wait (early read = 0, post-IT = 5000),
 * PS far-to-near transition, and active-low INT assertion and clear-on-read. */
#include "board.h"
#include "hal.h"
#include "vcnl4040_drv.h"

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

    if (vcnl4040_init(BOARD_BUS) != HAL_OK)
        fail("ERR init\n");

    /* Set proximity high threshold = 500 counts before arming PS_INT=close (far at 150 mm < 50; near at 10 mm ~2000).
     */
    if (vcnl4040_write_word(BOARD_BUS, VCNL4040_CMD_PS_THDH, 500u) != HAL_OK ||
        vcnl4040_write_word(BOARD_BUS, VCNL4040_CMD_PS_CONF12, 0x0100u) != HAL_OK)
        fail("ERR thd\n");

    /* Reading 8 ms after enabling ALS (before the first 80 ms Table 14 integration window finishes) must return 0. */
    hal_sleep_ms(8);
    uint16_t ps = 0, als = 0;
    if (vcnl4040_read_als(BOARD_BUS, &als) != HAL_OK)
        fail("ERR r0\n");
    if (als == 0u)
        hal_uart_puts(BOARD_SERIAL, "early=0\n");
    else
        fail("ERR early\n");

    /* Wait past the first 80 ms ALS integration period (~92 ms total elapsed since ALS_SD cleared). */
    hal_sleep_ms(84);
    if (vcnl4040_read_ps(BOARD_BUS, &ps) != HAL_OK || vcnl4040_read_als(BOARD_BUS, &als) != HAL_OK)
        fail("ERR r1\n");
    /* At 500 lx with 0.1 lx/step (80 ms IT), ALS = 5000 counts; PS at 150 mm < 50 counts; INT idle high. */
    if (ps < 50u && als >= 4990u && als <= 5010u && hal_pin_read(BOARD_IRQ) != 0)
        hal_uart_puts(BOARD_SERIAL, "far=OK\n");
    else
        fail("ERR far\n");

    /* Stimulus moves to 10 mm / 1200 lx at 130 ms; wait past the next 80 ms ALS integration completion (~225 ms). */
    hal_sleep_ms(115);
    if (vcnl4040_read_ps(BOARD_BUS, &ps) != HAL_OK || vcnl4040_read_als(BOARD_BUS, &als) != HAL_OK)
        fail("ERR r2\n");
    uint8_t flags = 0;
    int irq_asserted = (hal_pin_read(BOARD_IRQ) == 0);
    if (vcnl4040_read_int_flags(BOARD_BUS, &flags) != HAL_OK)
        fail("ERR flg\n");
    /* At 10 mm PS ~ 2000 (> 500 threshold), ALS = 12000, INT low -> cleared to high after flag read. */
    if (ps > 1500u && als >= 11990u && als <= 12010u && irq_asserted && (flags & VCNL4040_INT_PS_CLOSE) != 0u &&
        hal_pin_read(BOARD_IRQ) != 0)
        hal_uart_puts(BOARD_SERIAL, "near=OK\n");
    else
        fail("ERR near\n");

    for (;;)
        hal_sleep_ms(20);
}
