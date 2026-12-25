/* Verifies LM75B 11-bit temperature readout (0.125 C step) and OS comparator trip/release hysteresis. */
#include "board.h"
#include "hal.h"
#include "lm75b_drv.h"

static void fail(const char *msg) {
    hal_uart_puts(BOARD_SERIAL, msg);
    for (;;)
        hal_sleep_ms(20);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);

    /* Configure comparator mode, active-low OS, 1-fault queue; Tos = 50.0 C (100), Thyst = 45.0 C (90). */
    if (lm75b_config(BOARD_BUS, BOARD_TS_ADDRESS, false, false, false, 0u) != HAL_OK)
        fail("ERR cfg\n");
    if (lm75b_set_thresholds(BOARD_BUS, BOARD_TS_ADDRESS, 100, 90) != HAL_OK)
        fail("ERR thr\n");

    int32_t mc = 0;
    if (lm75b_read_millicelsius(BOARD_BUS, BOARD_TS_ADDRESS, &mc) != HAL_OK)
        fail("ERR rd1\n");
    if (mc == 25125 && hal_pin_read(BOARD_OS) != 0)
        hal_uart_puts(BOARD_SERIAL, "t1=OK\n");
    else
        fail("ERR t1\n");

    /* Temperature jumps to 60 C at 60 ms; next 100 ms conversion is at 110 ms -> OS pulls LOW. */
    hal_sleep_ms(105);
    if (lm75b_read_millicelsius(BOARD_BUS, BOARD_TS_ADDRESS, &mc) != HAL_OK)
        fail("ERR rd2\n");
    if (mc == 60000 && hal_pin_read(BOARD_OS) == 0)
        hal_uart_puts(BOARD_SERIAL, "hot=OK\n");
    else
        fail("ERR hot\n");

    /* Temperature drops to 40 C (< Thyst = 45 C) at 150 ms; next conversion at 210 ms -> OS releases HIGH. */
    hal_sleep_ms(105);
    if (lm75b_read_millicelsius(BOARD_BUS, BOARD_TS_ADDRESS, &mc) != HAL_OK)
        fail("ERR rd3\n");
    if (mc == 40000 && hal_pin_read(BOARD_OS) != 0)
        hal_uart_puts(BOARD_SERIAL, "cool=OK\n");
    else
        fail("ERR cool\n");

    for (;;)
        hal_sleep_ms(20);
}
