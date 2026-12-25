/* Verifies vl53l1x_drv 16-bit ID readout (0xEACC), 350 mm / 3400 mm long-range measurements, and out-of-range status.
 */
#include "board.h"
#include "hal.h"
#include "vl53l1x_drv.h"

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
    hal_sleep_ms(5);

    uint16_t sid = 0;
    if (vl53l1x_read_id(BOARD_BUS, &sid) != HAL_OK || sid != VL53L1X_SENSOR_ID) {
        hal_uart_puts(BOARD_SERIAL, "ERR id\n");
        for (;;)
            hal_sleep_ms(20);
    }
    put_u("id=", sid);
    hal_uart_puts(BOARD_SERIAL, "\n");

    if (vl53l1x_init(BOARD_BUS, true, VL53L1X_DIST_LONG) != HAL_OK || vl53l1x_start(BOARD_BUS) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR init\n");
        for (;;)
            hal_sleep_ms(20);
    }

    for (unsigned k = 0; k < 3u; k++) {
        uint16_t mm = 0;
        bool valid = false;
        if (vl53l1x_read_mm(BOARD_BUS, &mm, &valid) != HAL_OK) {
            hal_uart_puts(BOARD_SERIAL, "ERR meas\n");
            for (;;)
                hal_sleep_ms(20);
        }
        put_u("d=", mm);
        put_u(" v=", valid ? 1u : 0u);
        hal_uart_puts(BOARD_SERIAL, "\n");
        if (k < 2u) {
            (void)vl53l1x_stop(BOARD_BUS);
            hal_sleep_ms(40);
            (void)vl53l1x_start(BOARD_BUS);
        }
    }
    (void)vl53l1x_stop(BOARD_BUS);

    for (;;)
        hal_sleep_ms(20);
}
