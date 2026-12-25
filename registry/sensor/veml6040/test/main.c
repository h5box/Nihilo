/* Verifies VEML6040 40 ms integration wait (early read = 0) and two RGBW light states. */
#include "board.h"
#include "hal.h"
#include "veml6040_drv.h"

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

    /* Enable 40 ms auto integration mode (IT=0, AF=0, SD=0). */
    if (veml6040_config(BOARD_BUS, BOARD_RGB_ADDRESS, VEML6040_IT_40MS, false, false, false) != HAL_OK)
        fail("ERR cfg\n");

    /* Reading at 5 ms (before 40 ms integration finishes) must still see 0. */
    hal_sleep_ms(5);
    veml6040_rgbw d = {0};
    if (veml6040_read_rgbw(BOARD_BUS, BOARD_RGB_ADDRESS, &d) != HAL_OK)
        fail("ERR rd0\n");
    if (d.green == 0u && d.red == 0u && d.blue == 0u)
        hal_uart_puts(BOARD_SERIAL, "early=0\n");
    else
        fail("ERR early\n");

    /* After 40 ms integration completes: 500 lux -> ~1987 G, ~1589 R, ~1192 B. */
    hal_sleep_ms(40);
    if (veml6040_read_rgbw(BOARD_BUS, BOARD_RGB_ADDRESS, &d) != HAL_OK)
        fail("ERR rd1\n");
    uint32_t mlux = veml6040_green_millilux(d.green, VEML6040_IT_40MS);
    if (mlux >= 498000u && mlux <= 502000u && d.red >= 1580u && d.red <= 1600u && d.blue >= 1185u && d.blue <= 1200u)
        hal_uart_puts(BOARD_SERIAL, "c1=OK\n");
    else
        fail("ERR c1\n");

    /* Stimulus steps to 1000 lux (red_ratio=1.2, blue_ratio=0.4) at 80 ms; wait for next 40 ms cycle. */
    hal_sleep_ms(65);
    if (veml6040_read_rgbw(BOARD_BUS, BOARD_RGB_ADDRESS, &d) != HAL_OK)
        fail("ERR rd2\n");
    mlux = veml6040_green_millilux(d.green, VEML6040_IT_40MS);
    if (mlux >= 996000u && mlux <= 1004000u && d.red >= 4750u && d.red <= 4790u && d.blue >= 1580u && d.blue <= 1600u)
        hal_uart_puts(BOARD_SERIAL, "c2=OK\n");
    else
        fail("ERR c2\n");

    for (;;)
        hal_sleep_ms(20);
}
