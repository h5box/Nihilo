/* Prints what the sensor tells, in mg and tenths of a degree a second. */
#include "board.h"
#include "hal.h"
#include "icm45686_drv.h"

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

static int set(uint8_t reg, uint8_t value) {
    const uint8_t out[2] = {reg, value};
    return hal_i2c_write(BOARD_BUS, BOARD_IMU_ADDRESS, out, 2);
}

/* Two neighbours behind the registers: the address once, then the data register twice. */
static int behind(uint16_t reg) {
    const uint8_t at[3] = {0x7c, (uint8_t)(reg >> 8), (uint8_t)reg}, data = 0x7e;
    uint8_t first = 0, second = 0;
    int e = hal_i2c_write(BOARD_BUS, BOARD_IMU_ADDRESS, at, 3);
    hal_delay_us(4);
    if (!e)
        e = hal_i2c_write_read(BOARD_BUS, BOARD_IMU_ADDRESS, &data, 1, &first, 1);
    hal_delay_us(4);
    if (!e)
        e = hal_i2c_write_read(BOARD_BUS, BOARD_IMU_ADDRESS, &data, 1, &second, 1);
    hal_uart_puts(BOARD_SERIAL, "behind ");
    number(first);
    number(second);
    hal_uart_puts(BOARD_SERIAL, "\n");
    return e;
}

static int warm(void) {
    const uint8_t reg = 0x0c;
    uint8_t in[2] = {0, 0};
    int e = hal_i2c_write_read(BOARD_BUS, BOARD_IMU_ADDRESS, &reg, 1, in, 2);
    number((int16_t)(in[1] << 8 | in[0]) / 128);
    hal_uart_puts(BOARD_SERIAL, "degrees above 25\n");
    return e;
}

/* Is the spread of 60 samples within a quarter of 1130 ug and 54 thousandths of a degree a second? A step of
 * 0.49 mg adds little to that. */
static int judge(void) {
    enum { MANY = 60 };
    static int32_t up[MANY], turn[MANY];
    imu_sample s;
    int32_t up_mean = 0, turn_mean = 0;
    uint32_t up_squares = 0, turn_squares = 0;
    for (int i = 0; i < MANY; i++) {
        int e = icm45686_read(BOARD_BUS, BOARD_IMU_ADDRESS, &s);
        if (e)
            return e;
        up[i] = s.milli_g[0] * 100;
        turn[i] = s.milli_dps[0];
        up_mean += up[i];
        turn_mean += turn[i];
        hal_sleep_ms(2);
    }
    up_mean /= MANY;
    turn_mean /= MANY;
    for (int i = 0; i < MANY; i++) {
        up_squares += (uint32_t)((up[i] - up_mean) * (up[i] - up_mean));
        turn_squares += (uint32_t)((turn[i] - turn_mean) * (turn[i] - turn_mean));
    }
    up_squares /= MANY - 1;
    turn_squares /= MANY - 1;
    bool fits = up_squares > 85 * 85 && up_squares < 141 * 141 && turn_squares > 40 * 40 && turn_squares < 68 * 68;
    hal_uart_puts(BOARD_SERIAL, fits ? "quiet as promised\n" : "not as quiet as promised\n");
    return 0;
}

int main(void) {
    imu_sample s;
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    int e = icm45686_start(BOARD_BUS, BOARD_IMU_ADDRESS);
    if (!e)
        e = icm45686_read(BOARD_BUS, BOARD_IMU_ADDRESS, &s);
    tell("ICM45686 ", e, &s);
#ifdef BOARD_SECOND
    /* Samples at INT2, forgetting that it belongs to the second interface. */
    if (!e)
        e = set(0x56, 0x04);
#else
    (void)set;
#endif
    if (!e)
        e = warm();
    if (!e)
        e = behind(0xa4ac);
    if (!e)
        e = judge();
    if (e)
        hal_uart_puts(BOARD_SERIAL, "ERR\n");
    for (;;)
        hal_sleep_ms(1000);
}
