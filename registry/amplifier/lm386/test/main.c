/* A tone and a pause, again and again. */
#include "board.h"
#include "hal.h"

int main(void) {
    for (;;) {
        hal_pwm_set(BOARD_WHISTLE, 1000, 500);
        hal_sleep_ms(320);
        hal_pwm_set(BOARD_WHISTLE, 0, 0);
        hal_sleep_ms(80);
    }
}
