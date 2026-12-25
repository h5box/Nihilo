#include "say.h"

#include "hal_half.h"

int main(void) {
    say_begin();
    hal_half_init(BOARD_BUS, 250000, HAL_NO_PIN);
    int result = hal_half_format(BOARD_BUS, 'E', 1), refused = hal_half_format(BOARD_BUS, 'e', 1);
    say("ready");
    say_number(result);
    say_number(refused);
    say("\n");
    hal_half_write(BOARD_BUS, "ask", 3);
    char got[3] = "";
    for (int n = 0; n < 2;) {
        int c = hal_half_get(BOARD_BUS);
        if (c < 0)
            hal_idle();
        else
            got[n++] = (char)c;
    }
    hal_sleep_ms(1);
    hal_half_write(BOARD_BUS, " go", 3);
    say(got);
    say_number((int32_t)hal_half_damaged(BOARD_BUS));
    say("\n");
    rest();
}
