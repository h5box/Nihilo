/* Verifies emc2301_drv IDs, 50% PWM -> ~3000 RPM tach readout, and locked-rotor stall ALERT detection. */
#include "board.h"
#include "emc2301_drv.h"
#include "hal.h"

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

    if (emc2301_init(BOARD_BUS, BOARD_CTL_ADDRESS, false, true) != HAL_OK)
        fail("ERR init\n");
    if (emc2301_set_duty(BOARD_BUS, BOARD_CTL_ADDRESS, 128u) != HAL_OK)
        fail("ERR duty\n");

    hal_sleep_ms(40);
    uint32_t rpm = 0u;
    bool stalled = true;
    if (emc2301_read_rpm(BOARD_BUS, BOARD_CTL_ADDRESS, &rpm) != HAL_OK ||
        emc2301_is_stalled(BOARD_BUS, BOARD_CTL_ADDRESS, &stalled) != HAL_OK)
        fail("ERR rd1\n");
    if (rpm >= 2700u && rpm <= 3300u && !stalled && hal_pin_read(BOARD_ALERT) != 0)
        hal_uart_puts(BOARD_SERIAL, "rpm=OK\n");
    else
        fail("ERR rpm\n");

    /* Rotor stalls at 100 ms; wait for stall timeout and verify F1STL + active-low ALERT. */
    hal_sleep_ms(120);
    if (emc2301_read_rpm(BOARD_BUS, BOARD_CTL_ADDRESS, &rpm) != HAL_OK ||
        emc2301_is_stalled(BOARD_BUS, BOARD_CTL_ADDRESS, &stalled) != HAL_OK)
        fail("ERR rd2\n");
    if (rpm == 0u && stalled && hal_pin_read(BOARD_ALERT) == 0)
        hal_uart_puts(BOARD_SERIAL, "stall=OK\n");
    else
        fail("ERR stall\n");

    for (;;)
        hal_sleep_ms(20);
}
