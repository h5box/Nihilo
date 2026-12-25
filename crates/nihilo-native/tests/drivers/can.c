#include "say.h"

#include "hal_can.h"

static int send(uint32_t id, bool extended, uint8_t length, uint8_t first) {
    hal_can_frame f = {.id = id, .extended = extended, .length = length, .data = {first}};
    return hal_can_send(BOARD_NET, &f);
}

int main(void) {
    say_begin();
    /* Whoever does not look at what the start says finds a bus that is off, not registers without a clock. */
    say("refused");
    say_number(hal_can_init(BOARD_NET, 3, 0));
    say_number(hal_can_accept(BOARD_NET, 0, 0, false));
    say_number(send(1, false, 1, 0));
    say_number(hal_can_status(BOARD_NET).state);
    say("\ninit");
    say_number(hal_can_init(BOARD_NET, 1000000, 0));
    say_number(hal_can_accept(BOARD_NET, 0x123, 0x7ff, false));
    say("\n");
    for (int n = 0; n < 2;) {
        hal_can_frame f;
        if (hal_can_get(BOARD_NET, &f)) {
            n++;
            say_hex(f.id, 3);
            say_number(f.length);
            say_hex(f.data[0], 2);
            say("\n");
        }
    }
    /* Three at once: they leave in this order, not in that of their identifiers. */
    int e[3] = {send(0x456, false, 1, 'A'), send(0x12345678, true, 8, 'B'), send(7, false, 1, 'C')};
    say("sent");
    for (int i = 0; i < 3; i++) {
        say_number(e[i]);
    }
    say("\nimpossible");
    say_number(send(0x800, false, 1, 0));
    say_number(send(1, false, 9, 0));
    hal_sleep_ms(5);
    hal_can_health now = hal_can_status(BOARD_NET);
    say("\nhealth");
    say_number(now.state);
    say_number(now.send_errors);
    say_number(now.receive_errors);
    say_number((int32_t)now.lost);
    say("\ndone\n");
    rest();
}
