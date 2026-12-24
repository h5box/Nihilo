#include "say.h"

#include "hal_encoder.h"

/* One edge of a or b, a leading b on the way up. */
static void turn(int edges) {
    static uint32_t at;
    for (int step = edges < 0 ? -1 : 1; edges; edges -= step) {
        at += (uint32_t)step;
        hal_pin_write(BOARD_A, (at & 3) == 1 || (at & 3) == 2);
        hal_pin_write(BOARD_B, (at & 3) >= 2);
        hal_delay_us(5);
    }
}
static void show(const char *name) {
    say(name);
    say_number((int32_t)hal_encoder_read(BOARD_DISC));
    say("\n");
}

int main(void) {
    say_begin();
    hal_pin_mode(BOARD_A, HAL_OUT);
    hal_pin_mode(BOARD_B, HAL_OUT);
    hal_pin_write(BOARD_A, false);
    hal_pin_write(BOARD_B, false);
    hal_delay_us(10);
    say("init");
    say_number(hal_encoder_init(BOARD_DISC, 100));
    show("");
    turn(10);
    show("forward");
    turn(92);
    show("round");
    turn(-5);
    show("back");
    say("done\n");
    rest();
}
