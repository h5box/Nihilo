/* Prints what the sensor tells, in mg, tenths of a degree a second and thousandths of a degree. */
#include "board.h"
#include "hal.h"
#include "mpu6050_drv.h"

static void number(int32_t value) {
    char text[16];
    int at = sizeof text;
    uint32_t left = value < 0 ? -(uint32_t)value : (uint32_t)value;
    text[--at] = 0;
    text[--at] = ' ';
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (value < 0)
        text[--at] = '-';
    hal_uart_puts(BOARD_SERIAL, text + at);
}

static void tell(const char *name, int error, const imu_sample *s) {
    hal_uart_puts(BOARD_SERIAL, name);
    if (error) {
        hal_uart_puts(BOARD_SERIAL, "ERR\n");
        return;
    }
    for (int i = 0; i < 3; i++)
        number(s->milli_g[i]);
    for (int i = 0; i < 3; i++) {
        int32_t half = s->milli_dps[i] < 0 ? -50 : 50;
        number((s->milli_dps[i] + half) / 100);
    }
    hal_uart_puts(BOARD_SERIAL, "\n");
}

int main(void) {
    imu_sample s;
    int32_t celsius = 0;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    int e = mpu6050_start(BOARD_BUS, BOARD_IMU_ADDRESS);
    for (;;) {
        if (!e)
            e = mpu6050_read(BOARD_BUS, BOARD_IMU_ADDRESS, &s);
        if (!e)
            e = mpu6050_read_temperature(BOARD_BUS, BOARD_IMU_ADDRESS, &celsius);
        tell("MPU6050 ", e, &s);
        if (!e)
            number(celsius);
        hal_sleep_ms(20);
    }
}
