/* Tells the angle of the shaft in tenths of a degree, from both outputs of each pair. */
#include "board.h"
#include "hal.h"
#include "tmag6180_drv.h"

static int32_t between(hal_adc plus, hal_adc minus) {
    return (int32_t)hal_adc_read(plus) - hal_adc_read(minus);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_pin_mode(BOARD_Q0, HAL_IN);
    hal_pin_mode(BOARD_Q1, HAL_IN);
    for (;;) {
        int32_t sine = between(BOARD_SIN_P, BOARD_SIN_N), cosine = between(BOARD_COS_P, BOARD_COS_N);
        uint32_t steps = tmag6180_angle(sine, cosine, hal_pin_read(BOARD_Q0), hal_pin_read(BOARD_Q1));
        uint32_t tenths = (steps * 3600 + 32768) >> 16;
        char text[] = "at 0000 ";
        for (int i = 6; i > 2; i--, tenths /= 10)
            text[i] = (char)('0' + tenths % 10);
        hal_uart_puts(BOARD_SERIAL, text);
        hal_sleep_ms(1);
    }
}
