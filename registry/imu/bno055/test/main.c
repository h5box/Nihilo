/* Tells how the board stands: heading, roll and pitch in 1/16 of a degree, the quaternion, what is left of the
 * acceleration without gravity in mg, and how well it is calibrated. First with north, then without. */
#include "bno055_drv.h"
#include "board.h"
#include "hal.h"

#define IMU 0x28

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

static int tell(const char *mode, int samples) {
    bno055_attitude a;
    imu_sample s;
    uint8_t good = 0;
    int8_t celsius = 0;
    for (int n = 0; n < samples; n++) {
        int e = bno055_read_attitude(BOARD_BUS, IMU, &a);
        if (!e)
            e = bno055_read(BOARD_BUS, IMU, &s);
        if (!e)
            e = bno055_calibration(BOARD_BUS, IMU, &good);
        if (!e)
            e = bno055_read_temperature(BOARD_BUS, IMU, &celsius);
        if (e)
            return e;
        hal_uart_puts(BOARD_SERIAL, mode);
        number(a.heading);
        number(a.roll);
        number(a.pitch);
        for (int i = 0; i < 4; i++)
            number(a.quaternion[i]);
        for (int i = 0; i < 3; i++)
            number(a.milli_g[i]);
        hal_uart_puts(BOARD_SERIAL, "| ");
        for (int i = 0; i < 3; i++)
            number(s.milli_g[i]);
        for (int i = 0; i < 3; i++)
            number(s.milli_dps[i]);
        number(good);
        number(celsius);
        hal_uart_puts(BOARD_SERIAL, "\n");
        hal_sleep_ms(20);
    }
    return 0;
}

int main(void) {
    bno055_profile profile;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    int e = bno055_start(BOARD_BUS, IMU, BNO055_NDOF, 0);
    hal_sleep_ms(50);
    if (!e)
        e = tell("NDOF ", 5);
    if (!e)
        e = bno055_save(BOARD_BUS, IMU, &profile);
    if (!e) {
        hal_uart_puts(BOARD_SERIAL, "OFF ");
        for (int i = 0; i < 9; i++)
            number((int16_t)(profile.bytes[2 * i + 1] << 8 | profile.bytes[2 * i]));
        e = bno055_start(BOARD_BUS, IMU, BNO055_IMU, &profile);
    }
    hal_sleep_ms(50);
    if (!e)
        e = tell("IMU ", 1000);
    hal_uart_puts(BOARD_SERIAL, "ERR ");
    number(e);
    for (;;)
        hal_sleep_ms(1000);
}
