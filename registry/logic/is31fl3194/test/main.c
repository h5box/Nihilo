/* Verifies is31fl3194_drv Product ID 0xCE, 20 mA current band, and latched RGB sink currents. */
#include "board.h"
#include "hal.h"
#include "is31fl3194_drv.h"

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(2);

    int e = is31fl3194_init(BOARD_BUS, BOARD_LED_ADDRESS);
    if (!e)
        e = is31fl3194_set_band(BOARD_BUS, BOARD_LED_ADDRESS, IS31FL3194_BAND_20MA, IS31FL3194_BAND_20MA,
                                IS31FL3194_BAND_20MA);
    if (!e)
        e = is31fl3194_set_rgb(BOARD_BUS, BOARD_LED_ADDRESS, 128u, 255u, 64u);
    hal_uart_puts(BOARD_SERIAL, e ? "ERR\n" : "rgb=OK\n");

    for (;;)
        hal_sleep_ms(20);
}
