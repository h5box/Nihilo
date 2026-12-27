/* The AT32M416: sends back what it hears, each byte one more. */
#include "board.h"
#include "hal.h"

int main(void) {
    hal_uart_init(BOARD_LINK, 1000000);
    hal_pwm_set(BOARD_GLOW, 1000, 250);
    for (;;) {
        for (int got; (got = hal_uart_get(BOARD_LINK)) >= 0;)
            hal_uart_write(BOARD_LINK, &(uint8_t){(uint8_t)(got + 1)}, 1);
        hal_idle();
    }
}
