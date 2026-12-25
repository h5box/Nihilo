/* Verifies SGP41 conditioning (0x2612), dual VOC+NOx raw reads (0x2619), and heater-off (0x3615). */
#include "board.h"
#include "hal.h"
#include "sgp41_drv.h"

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

    uint16_t voc = 0u, nox = 0u;
    if (sgp41_conditioning(BOARD_BUS, BOARD_GAS_ADDRESS, SGP41_DEFAULT_CENTI_C, SGP41_DEFAULT_CENTI_RH, &voc) != HAL_OK)
        fail("ERR cond\n");
    if (voc >= 29900u && voc <= 30100u)
        hal_uart_puts(BOARD_SERIAL, "cond=OK\n");
    else
        fail("ERR condv\n");

    if (sgp41_measure_raw(BOARD_BUS, BOARD_GAS_ADDRESS, SGP41_DEFAULT_CENTI_C, SGP41_DEFAULT_CENTI_RH, &voc, &nox) !=
        HAL_OK)
        fail("ERR m1\n");
    if (voc >= 29900u && voc <= 30100u && nox >= 14900u && nox <= 15100u)
        hal_uart_puts(BOARD_SERIAL, "clean=OK\n");
    else
        fail("ERR clean\n");

    /* Stimulus quadruples VOC (0.5 -> 2.0 ppm, -1740 ticks) and NOx (0.05 -> 0.2 ppm, +2960 ticks) at 140 ms. */
    hal_sleep_ms(25);
    if (sgp41_measure_raw(BOARD_BUS, BOARD_GAS_ADDRESS, SGP41_DEFAULT_CENTI_C, SGP41_DEFAULT_CENTI_RH, &voc, &nox) !=
        HAL_OK)
        fail("ERR m2\n");
    if (voc >= 28160u && voc <= 28360u && nox >= 17860u && nox <= 18060u &&
        sgp41_heater_off(BOARD_BUS, BOARD_GAS_ADDRESS) == HAL_OK)
        hal_uart_puts(BOARD_SERIAL, "event=OK\n");
    else
        fail("ERR event\n");

    for (;;)
        hal_sleep_ms(20);
}
