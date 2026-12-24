/* Converts, puts out pulses, keeps time and answers in main() and in an interrupt, and drives a bridge. */
#include "board.h"
#include "hal.h"
#include "hal_motor.h"
#include "hal_timer.h"

static void beat(void *context) {
    (void)context;
    hal_pin_write(BOARD_BEAT, !hal_pin_read(BOARD_BEAT));
}

static void step(void *context, const hal_motor_sample *now) {
    (void)context;
    hal_motor_duty(BOARD_DRIVE, 16384, 32768, now->current[0] / 2);
}

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_BEAT, HAL_OUT);
    hal_pin_mode(BOARD_SECOND, HAL_OUT);
    hal_every(1000, beat, NULL);
    static const hal_motor_setup setup = {
        .pwm_hertz = 20000,
        .dead_time_ns = 500,
        .currents = 2,
        .current = {BOARD_AMPS_U, BOARD_AMPS_V},
        .trip = HAL_NO_PIN,
    };
    if (hal_motor_init(BOARD_DRIVE, &setup, step, NULL))
        for (;;)
            hal_idle();
    hal_motor_on(BOARD_DRIVE, true);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_init(BOARD_LINK, 115200);
    hal_uart_puts(BOARD_SERIAL, "ready\r\n");
    char line[16];
    uint32_t length = 0;
    for (uint32_t next = hal_millis();; next += 5) {
        hal_pwm_set(BOARD_PULSES, 20000, (hal_adc_read(BOARD_KNOB) * 1000u + 32767) / 65535);
        while ((int32_t)(hal_millis() - next) < 0) {
            int got = hal_uart_get(BOARD_SERIAL);
            int from_big = hal_uart_get(BOARD_LINK);
            if (from_big >= 0)
                hal_uart_write(BOARD_SERIAL, &(uint8_t){(uint8_t)from_big}, 1);
            if (got == '\r' && length == 1 && line[0] == '?') {
                hal_uart_puts(BOARD_LINK, "?");
                length = 0;
            } else if (got == '\r') {
                line[length] = 0;
                hal_uart_puts(BOARD_SERIAL, "heard ");
                hal_uart_puts(BOARD_SERIAL, line);
                length = 0;
            } else if (got >= 0 && length < sizeof line - 1) {
                line[length++] = (char)got;
            } else {
                hal_idle();
            }
        }
        hal_pin_write(BOARD_SECOND, !hal_pin_read(BOARD_SECOND));
    }
}
