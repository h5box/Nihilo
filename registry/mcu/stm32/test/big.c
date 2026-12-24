/* What the STM32G474 has beyond the G431: turns its own encoder by a step in each millisecond, puts out half
 * of what it measures, and answers. */
#include "board.h"
#include "hal.h"
#include "hal_encoder.h"

static void put_number(uint32_t n) {
    if (n >= 10)
        put_number(n / 10);
    hal_uart_write(BOARD_LINK, &(uint8_t){(uint8_t)('0' + n % 10)}, 1);
}

/* One after the other they measure against V3V3, which the pulses of both chips move by 2 mV: 1.9 of the 3100
 * steps read here, and one more for the rounding. */
static bool agree(uint32_t a, uint32_t b) {
    uint32_t apart = a > b ? a - b : b - a;
    return apart <= 3 * 65535 / 4095;
}

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_PHASE_A, HAL_OUT);
    hal_pin_mode(BOARD_PHASE_B, HAL_OUT);
    if (hal_encoder_init(BOARD_SHAFT, 100000)) /* more than 16 bits */
        for (;;)
            hal_idle();
    hal_uart_init(BOARD_LINK, 115200);
    for (uint32_t next = hal_millis(), steps = 0;; next++) {
        while ((int32_t)(hal_millis() - next) < 0)
            hal_idle();
        steps++;
        hal_pin_write(BOARD_PHASE_A, (steps + 1) >> 1 & 1);
        hal_pin_write(BOARD_PHASE_B, steps >> 1 & 1);
        uint32_t knob = hal_adc_read(BOARD_KNOB), again = hal_adc_read(BOARD_AGAIN);
        hal_pwm_set(BOARD_HALF, 50000, (knob * 500u + 32767) / 65535);
        if (hal_uart_get(BOARD_LINK) == '?') {
            hal_uart_puts(BOARD_LINK, "steps ");
            put_number(hal_encoder_read(BOARD_SHAFT));
            hal_uart_puts(BOARD_LINK, agree(knob, again) ? " same" : " other");
        }
    }
}
