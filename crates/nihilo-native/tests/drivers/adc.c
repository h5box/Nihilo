#include "say.h"

int main(void) {
    say_begin();
    hal_sleep_ms(10);
    say_within("third", hal_adc_read(BOARD_THIRD), 65536 / 3 - 700, 65536 / 3 + 700);
    say_within("rest", hal_adc_read(BOARD_REST), 65536 * 2 / 3 - 700, 65536 * 2 / 3 + 700);
    say("done\n");
    rest();
}
