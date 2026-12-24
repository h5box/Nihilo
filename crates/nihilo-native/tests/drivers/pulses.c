#include "say.h"

static uint8_t next(void *state) {
    static const uint8_t bytes[] = {2, 1, 3};
    return bytes[(*(int *)state)++];
}

int main(void) {
    say_begin();
    say("sent");
    say_number(hal_pulses(BOARD_LIGHTS, (const uint8_t[]){0x0a, 0x20, 0x03}, 3, 350, 650, 1300));
    say("\n");
    while (hal_millis() < 50) {
        hal_idle();
    }
    int taken = 0;
    int e = hal_pulses_from(BOARD_LIGHTS, next, &taken, 3, 350, 650, 1300);
    say("sent");
    say_number(e);
    say_number(taken);
    say("\nimpossible");
    say_number(hal_pulses(BOARD_LIGHTS, (const uint8_t[]){1}, 1, 1, 2, 3));
    say("\n");
    rest();
}
