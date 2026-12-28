#include "say.h"

int main(void) {
    hal_init();
    say_begin();
    say("again");
    say_number(hal_reset_reason());
    say("\n");
    uint32_t since = hal_millis();
    hal_sleep_ms(20);
    say_within("slept", hal_millis() - since, 20, 21);
    rest();
}
