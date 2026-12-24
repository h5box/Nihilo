#include "say.h"

#include "hal_half.h"

HAL_IN_RAM int main(void) {
    say_begin();
    hal_sleep_ms(5); /* those on the wire are awake */
    int e = hal_half_init(BOARD_BUS, 1000000, BOARD_SENDS);
    uint32_t began = hal_micros();
    hal_half_write(BOARD_BUS, "ask", 3);
    uint32_t took = hal_micros() - began;
    say("ready");
    say_number(e);
    /* 30 bits, up to one more before the first, and 2 us to let go */
    say_within("", took, 30, 40);
    say(hal_half_get(BOARD_BUS) < 0 ? "nothing\n" : "itself\n");

    char text[6] = "";
    for (int n = 0; n < 5;) {
        int c = hal_half_get(BOARD_BUS);
        if (c >= 0) {
            text[n++] = (char)c;
        }
    }
    say("got ");
    say(text);
    say("\nimpossible");
    say_number(hal_half_init(BOARD_BUS, 0xffffffff, HAL_NO_PIN));
    say("\n");
    rest();
}
