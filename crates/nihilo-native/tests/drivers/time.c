#include "say.h"

int main(void) {
    say_begin();
    hal_pin_mode(BOARD_BEAT, HAL_OUT);
    hal_sleep_ms(10);
    say("beats\n");
    for (int i = 0; i < 300; i++) {
        hal_pin_write(BOARD_BEAT, i & 1);
        hal_delay_us(500);
    }
    uint32_t began = hal_micros();
    hal_sleep_ms(10);
    say_within("sleep", hal_micros() - began, 10000, 11100);

    began = hal_micros();
    uint32_t ms = hal_millis();
    hal_delay_us(20000);
    say_within("millis", (hal_millis() - ms) * 1000 + 1000 - (hal_micros() - began), 0, 2000);

    /* Whatever wakes the core up, it is not longer away than the slowest beat of any chip. */
    /* Nothing is on its way to the terminal any more, also where characters queue while the program goes on. */
    hal_sleep_ms(10);
    began = hal_micros();
    hal_idle();
    say_within("idle", hal_micros() - began, 0, 1200);

    say("asleep\n");
    hal_sleep_ms(100);
    say("awake\n");
    rest();
}
