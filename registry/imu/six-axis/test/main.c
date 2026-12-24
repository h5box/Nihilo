/* Prints what the sensors on the I2C bus tell, in mg and in tenths of a degree a second. */
#include "board.h"
#include "hal.h"
/* The boards in wrong/ have some of the sensors only. */
#ifdef BOARD_ICM42688_ADDRESS
#include "icm42688_drv.h"
#endif
#ifdef BOARD_LSM6DS3_ADDRESS
#include "lsm6ds3_drv.h"
#endif
#ifdef BOARD_QMI8658_ADDRESS
#include "qmi8658_drv.h"
#endif
#ifdef BOARD_LIS2DW12_ADDRESS
#include "lis2dw12_drv.h"
#endif
#if !defined BOARD_ICM42688_ADDRESS && !defined BOARD_LSM6DS3_ADDRESS && !defined BOARD_QMI8658_ADDRESS
typedef struct imu_sample {
    int16_t milli_g[3];
    int32_t milli_dps[3];
} imu_sample;
#endif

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
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
#ifdef BOARD_ICM42688_ADDRESS
    int icm42688 = icm42688_start(BOARD_BUS, BOARD_ICM42688_ADDRESS);
#endif
#ifdef BOARD_LSM6DS3_ADDRESS
    int lsm6ds3 = lsm6ds3_start(BOARD_BUS, BOARD_LSM6DS3_ADDRESS);
#endif
#ifdef BOARD_QMI8658_ADDRESS
    int qmi8658 = 0;
#endif
#ifdef BOARD_LIS2DW12_ADDRESS
    int lis2dw12 = 0;
#endif
    for (bool more = false;; more = true) {
#ifdef BOARD_ICM42688_ADDRESS
        if (!icm42688)
            icm42688 = icm42688_read(BOARD_BUS, BOARD_ICM42688_ADDRESS, &s);
        tell("ICM42688 ", icm42688, &s);
#endif
#ifdef BOARD_LSM6DS3_ADDRESS
        if (!lsm6ds3)
            lsm6ds3 = lsm6ds3_read(BOARD_BUS, BOARD_LSM6DS3_ADDRESS, &s);
        tell("LSM6DS3 ", lsm6ds3, &s);
#endif
#ifdef BOARD_QMI8658_ADDRESS
        if (!more)
            qmi8658 = qmi8658_start(BOARD_BUS, BOARD_QMI8658_ADDRESS);
        if (!qmi8658)
            qmi8658 = qmi8658_read(BOARD_BUS, BOARD_QMI8658_ADDRESS, &s);
        tell("QMI8658A ", qmi8658, &s);
#endif
#ifdef BOARD_LIS2DW12_ADDRESS
        if (!more)
            lis2dw12 = lis2dw12_start(BOARD_BUS, BOARD_LIS2DW12_ADDRESS);
        s = (imu_sample){0};
        if (!lis2dw12)
            lis2dw12 = lis2dw12_read(BOARD_BUS, BOARD_LIS2DW12_ADDRESS, s.milli_g);
        tell("LIS2DW12 ", lis2dw12, &s);
#endif
        (void)more;
        hal_sleep_ms(20);
    }
}
