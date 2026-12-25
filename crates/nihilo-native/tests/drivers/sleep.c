#include "hal_sleep.h"
#include "say.h"

int main(void) {
    say_begin();
    hal_pin_mode(BOARD_MARK, HAL_OUT);
    hal_pin_mode(BOARD_DOOR, HAL_IN);
    hal_pin_mode(BOARD_OTHER, HAL_IN);
    say_within("half", hal_adc_read(BOARD_HALF), 32768 - 700, 32768 + 700);
    say("begins\n");
    hal_sleep_ms(10);
    uint32_t began = hal_millis(), returned = 0;
    for (int i = 0; i < 4; i++) {
        hal_pin_write(BOARD_MARK, !(i & 1));
        returned += hal_sleep_deep(100);
    }
    say_within("time", hal_millis() - began, 400, 406);
    say_within("returns", returned, 400, 404);
    began = hal_micros();
    hal_sleep_ms(1);
    say_within("ticks", hal_micros() - began, 900, 2100);

    if (hal_pin_wakes(BOARD_DOOR, true))
        say("refused\n");
    began = hal_millis();
    uint32_t slept = hal_sleep_deep(5000);
    say(hal_pin_read(BOARD_DOOR) ? "door 1" : "door 0");
    say_within("", slept, 0, 400);
    hal_delay_us(50000);
    slept = hal_sleep_deep(5000);
    say(hal_pin_read(BOARD_DOOR) ? "door 1" : "door 0");
    say_within("", slept, 0, 1);

    hal_pin_wakes(BOARD_DOOR, false);
    say_within("deaf", hal_sleep_deep(200), 200, 204);
    /* The converter had to rest too. */
    say_within("still", hal_adc_read(BOARD_HALF), 32768 - 700, 32768 + 700);
    rest();
}
