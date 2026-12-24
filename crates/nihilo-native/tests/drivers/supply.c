#include "say.h"

static void look(uint32_t millivolts) {
    say_within("third", hal_adc_read(BOARD_THIRD), 65536 / 3 - 700, 65536 / 3 + 700);
    say_within("rest", hal_adc_read(BOARD_REST), 65536 * 2 / 3 - 700, 65536 * 2 / 3 + 700);
    /* No reference inside a chip is worse than 4 %. */
    say_within("supply", hal_supply_mv(), millivolts * 96 / 100, millivolts * 104 / 100);
}

int main(void) {
    say_begin();
    hal_sleep_ms(10);
    look(3300);
    while (hal_millis() < 70) {
        hal_idle();
    }
    look(3000);
    say("done\n");
    rest();
}
