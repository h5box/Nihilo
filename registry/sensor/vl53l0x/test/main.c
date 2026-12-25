/* Verifies vl53l0x_drv chip ID readout, valid near/mid ranging, and out-of-range status. */
#include "board.h"
#include "hal.h"
#include "vl53l0x_drv.h"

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
    hal_sleep_ms(5); /* Wait > 1.2 ms tBOOT */

    uint8_t mid = 0, mtype = 0;
    if (vl53l0x_read_id(BOARD_BUS, &mid, &mtype) != HAL_OK || mid != VL53L0X_MODEL_ID || mtype != 0xaau) {
        hal_uart_puts(BOARD_SERIAL, "ERR id\n");
        for (;;)
            hal_sleep_ms(20);
    }
    put_u("id=", mid);
    hal_uart_puts(BOARD_SERIAL, "\n");

    if (vl53l0x_init(BOARD_BUS, true) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR init\n");
        for (;;)
            hal_sleep_ms(20);
    }

    for (unsigned k = 0; k < 3u; k++) {
        uint16_t mm = 0;
        bool valid = false;
        if (vl53l0x_measure_mm(BOARD_BUS, &mm, &valid) != HAL_OK) {
            hal_uart_puts(BOARD_SERIAL, "ERR meas\n");
            for (;;)
                hal_sleep_ms(20);
        }
        put_u("d=", mm);
        put_u(" v=", valid ? 1u : 0u);
        hal_uart_puts(BOARD_SERIAL, "\n");
        if (k < 2u)
            hal_sleep_ms(45);
    }

    for (;;)
        hal_sleep_ms(20);
}
