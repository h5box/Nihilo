/* Plays 1 kHz and 2 kHz tones on TPA3116D2, then asserts MUTE and SDZ to verify silence. */
#include "board.h"
#include "hal.h"

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_SDZ, HAL_OUT);
    hal_pin_mode(BOARD_MUTE, HAL_OUT);
    hal_pin_write(BOARD_SDZ, false);
    hal_pin_write(BOARD_MUTE, true);
    hal_sleep_ms(20);

    hal_pwm_set(BOARD_WHISTLE, 1000, 500);
    hal_pin_write(BOARD_SDZ, true);
    hal_pin_write(BOARD_MUTE, false);
    hal_sleep_ms(350);

    hal_pwm_set(BOARD_WHISTLE, 2000, 500);
    hal_sleep_ms(350);

    hal_pin_write(BOARD_MUTE, true);
    hal_pin_write(BOARD_SDZ, false);
    hal_pwm_set(BOARD_WHISTLE, 0, 0);
    for (;;)
        hal_sleep_ms(50);
}
