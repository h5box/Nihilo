/* Configures BMI323 latched data-ready on INT1, verifies INT1 assertion and clear-on-read,
 * then prints 6-axis acceleration (mg) and angular rate (0.1 dps) over UART. */
#include "bmi323_drv.h"
#include "board.h"
#include "hal.h"

static int wr16(uint8_t reg, uint16_t val) {
    uint8_t buf[3] = {reg, (uint8_t)(val & 0xFFu), (uint8_t)(val >> 8)};
    return hal_i2c_write(BOARD_BUS, BOARD_IMU_ADDRESS, buf, sizeof buf);
}

static int rd16(uint8_t reg, uint16_t *out) {
    uint8_t rx[4];
    int e = hal_i2c_write_read(BOARD_BUS, BOARD_IMU_ADDRESS, &reg, 1, rx, sizeof rx);
    if (!e)
        *out = (uint16_t)rx[2] | ((uint16_t)rx[3] << 8);
    return e;
}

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
    int e = bmi323_start(BOARD_BUS, BOARD_IMU_ADDRESS);
    /* Latched mode (INT_CONF=0x0001), INT1 active-high push-pull enabled (IO_INT_CTRL=0x0005),
     * acc_drdy mapped to INT1 (INT_MAP2=0x0400). */
    if (!e)
        e = wr16(0x39u, 0x0001u);
    if (!e)
        e = wr16(0x38u, 0x0005u);
    if (!e)
        e = wr16(0x3Bu, 0x0400u);

    if (!e) {
        int seen = 0;
        for (int tries = 0; tries < 25; tries++) {
            hal_sleep_ms(1);
            if (hal_pin_read(BOARD_IRQ) != 0) {
                seen = 1;
                break;
            }
        }
        uint16_t st = 0;
        if (!seen || rd16(0x0Du, &st) != 0 || (st & (1u << 13)) == 0u || hal_pin_read(BOARD_IRQ) != 0)
            hal_uart_puts(BOARD_SERIAL, "ERR INT1\n");
        else
            hal_uart_puts(BOARD_SERIAL, "INT1=OK\n");
    }

    for (;;) {
        if (!e)
            e = bmi323_read(BOARD_BUS, BOARD_IMU_ADDRESS, &s);
        hal_uart_puts(BOARD_SERIAL, "BMI323 ");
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
