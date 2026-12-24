/* Two tones and a pause. The amplifier sleeps while there is nothing to hear. */
#include "board.h"
#include "hal.h"

int main(void) {
    hal_pin_mode(BOARD_AWAKE, HAL_OUT);
    hal_pin_write(BOARD_AWAKE, false);
    hal_sleep_ms(20);
    for (;;) {
        hal_pwm_set(BOARD_WHISTLE, 1000, 500);
        hal_pin_write(BOARD_AWAKE, true);
        hal_sleep_ms(300);
        hal_pwm_set(BOARD_WHISTLE, 2000, 500);
        hal_sleep_ms(300);
        hal_pin_write(BOARD_AWAKE, false);
        hal_pwm_set(BOARD_WHISTLE, 0, 0);
        hal_sleep_ms(300);
    }
}
