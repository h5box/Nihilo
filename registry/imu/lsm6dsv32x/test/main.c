/* Prints LSM6DSV32X acceleration (mg) and angular rate (0.1 dps) over UART. */
#include "board.h"
#include "hal.h"
#include "lsm6dsv32x_drv.h"

static void put_num(int32_t value) {
    char text[16];
    int at = sizeof text;
    uint32_t left = value < 0 ? -(uint32_t)value : (uint32_t)value;
    text[--at] = 0;
    text[--at] = ' ';
    do
        text[--at] = (char)('0' + left % 10u);
    while (left /= 10u);
    if (value < 0)
        text[--at] = '-';
    hal_uart_puts(BOARD_SERIAL, text + at);
}

int main(void) {
    imu_sample s;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    int e = lsm6dsv32x_start(BOARD_BUS, BOARD_IMU_ADDRESS);
    for (;;) {
        if (!e)
            e = lsm6dsv32x_read(BOARD_BUS, BOARD_IMU_ADDRESS, &s);
        hal_uart_puts(BOARD_SERIAL, "LSM6DSV32 ");
        if (e) {
            hal_uart_puts(BOARD_SERIAL, "ERR\n");
        } else {
            for (int i = 0; i < 3; i++)
                put_num(s.milli_g[i]);
            for (int i = 0; i < 3; i++) {
                int32_t half = s.milli_dps[i] < 0 ? -50 : 50;
                put_num((s.milli_dps[i] + half) / 100);
            }
            hal_uart_puts(BOARD_SERIAL, "\n");
        }
        hal_sleep_ms(20);
    }
}
