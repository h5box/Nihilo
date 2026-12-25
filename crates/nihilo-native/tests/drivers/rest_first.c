#include "say.h"

int main(void) {
    hal_pwm_set(BOARD_FORWARDS, 10000, 0);
    hal_pwm_set(BOARD_BACKWARDS, 0, 0);
    say_begin();
    while (hal_millis() < 20) {
        hal_idle();
    }
    hal_pwm_set(BOARD_FORWARDS, 10000, 500);
    hal_pwm_set(BOARD_BACKWARDS, 10000, 250);
    rest();
}
