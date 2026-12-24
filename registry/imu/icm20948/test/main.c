/* Prints what the sensor tells, in mg, tenths of a degree a second, tenths of a
 * microtesla and thousandths of a degree. */
#include "board.h"
#include "hal.h"
#include "icm20948_drv.h"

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
}

#define IMU 0x68

int main(void) {
    imu_sample s;
    field_sample f;
    int32_t celsius = 0;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    int e = icm20948_start(BOARD_BUS, IMU);
    for (;;) {
        if (!e)
            e = icm20948_read(BOARD_BUS, IMU, &s);
        if (!e)
            e = icm20948_read_temperature(BOARD_BUS, IMU, &celsius);
        if (!e)
            e = icm20948_read_field(BOARD_BUS, &f);
        tell("ICM ", e, &s);
        for (int i = 0; !e && i < 3; i++)
            number(f.nanotesla[i] / 100);
        if (!e) {
            number(celsius);
            hal_uart_puts(BOARD_SERIAL, "\n");
        }
        hal_sleep_ms(20);
    }
}
