#include "board.h"
#include "hal.h"
#include "pca9685_drv.h"

#define ADDRESS BOARD_U_ADDRESS
#define HERTZ 50

int main(void) {
    int e;
    hal_init();
    hal_pin_write(BOARD_ENABLE, true);
    hal_pin_mode(BOARD_ENABLE, HAL_OUT);
    hal_i2c_init(BOARD_BUS, 400000);
    hal_uart_init(BOARD_SERIAL, 115200);
    /* An empty write asks whether anybody is there: at 0x70 until the driver has ended that. */
    uint8_t mode = 0;
    bool first = !hal_i2c_write(BOARD_BUS, 0x70, &mode, 1);
    e = pca9685_start(BOARD_BUS, ADDRESS, HERTZ);
    hal_uart_puts(BOARD_SERIAL,
                  first && hal_i2c_write(BOARD_BUS, 0x70, &mode, 1) ? "one address\r\n" : "0x70 is wrong\r\n");
    if (!e)
        e = pca9685_pulse(BOARD_BUS, ADDRESS, HERTZ, 0, 500);
    if (!e)
        e = pca9685_pulse(BOARD_BUS, ADDRESS, HERTZ, 7, 1500);
    if (!e)
        e = pca9685_pulse(BOARD_BUS, ADDRESS, HERTZ, 15, 2500);
    if (!e)
        e = pca9685_duty(BOARD_BUS, ADDRESS, 8, 4096);
    if (!e)
        e = pca9685_duty(BOARD_BUS, ADDRESS, 9, 0);
    hal_sleep_ms(10);
    hal_pin_write(BOARD_ENABLE, false);
    hal_uart_puts(BOARD_SERIAL, e ? "no answer\r\n" : "pulses run\r\n");
    hal_sleep_ms(600);
    hal_pin_write(BOARD_ENABLE, true);
    hal_uart_puts(BOARD_SERIAL, "stopped\r\n");
    for (;;)
        hal_sleep_ms(1000);
}
