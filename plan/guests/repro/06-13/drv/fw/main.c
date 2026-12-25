#include "hal.h"
#include "board.h"
#include "sts_servo.h"

int main(void) {
    hal_init();
    hal_uart_init(BOARD_BUS, 1000000);
    uint8_t buf[SERVO_PACKET];
    uint8_t goal[2] = { 0x80, 0x0F }; /* 3968 = +168.75 deg */
    hal_delay_us(10000);
    for (;;) {
        size_t n = servo_write(buf, 1, SERVO_REG_GOAL, goal, 2);
        hal_uart_write(BOARD_BUS, buf, n);
        hal_delay_us(50000);
    }
}
