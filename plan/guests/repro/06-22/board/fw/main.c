#include "hal.h"
#include "board.h"
#include "sts_servo.h"

int main(void) {
    hal_init();
    hal_uart_init(BOARD_BUS, 1000000);
    uint8_t buf[SERVO_PACKET];
    hal_delay_us(20000);
    uint8_t dn[2] = { 0x00, 0x04 };
    size_t n = servo_write(buf, 1, SERVO_REG_GOAL, dn, 2);
    hal_uart_write(BOARD_BUS, buf, n);
    for (;;) {
        hal_delay_us(50000);
    }
}
