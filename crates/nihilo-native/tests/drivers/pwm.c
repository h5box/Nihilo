#include "say.h"

int main(void) {
    say_begin();
    static const struct {
        uint32_t hertz, duty;
    } steps[] = {{10000, 300}, {2000, 800}, {2000, 1000}, {2000, 0}, {0, 500}};
    /* A step ends at a multiple of 50 ms, however long the start took. */
    while (hal_millis() < 10) {
        hal_idle();
    }
    for (uint32_t i = 0; i < sizeof steps / sizeof *steps; i++) {
        hal_pwm_set(BOARD_WAVE, steps[i].hertz, steps[i].duty);
        while (hal_millis() < 60 + 50 * i) {
            hal_idle();
        }
    }
    rest();
}
