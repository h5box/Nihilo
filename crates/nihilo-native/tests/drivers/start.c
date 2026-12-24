#include "say.h"

int main(void) {
    say_begin();
    say("start");
    say_number(hal_reset_reason());
    say("\n");
    if (hal_reset_reason() == HAL_RESET_WATCHDOG) {
        say("over\n");
        rest();
    }
    hal_watchdog_start(50);
    while (hal_millis() < 200) {
        hal_sleep_ms(20);
        hal_watchdog_feed();
    }
    say("fed\n");
    for (;;) {
    }
}
