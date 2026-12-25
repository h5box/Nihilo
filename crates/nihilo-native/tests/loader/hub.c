// Finds the board, says what runs there, and brings it the image of image.h.
#include "bus_update.h"
#include "image.h"
#include "say.h"

static bus_update job;
static uint32_t board;

static void status(const loader_status *s) {
    say("board");
    say_number(s->flags);
    say_number((int32_t)s->version);
    say(" ");
    say(s->is_for.board);
    say(" ");
    say(s->is_for.chip);
    say("\n");
}

int main(void) {
    say_begin();
    hal_can_init(BOARD_BUS, 1000000, 5000000);
    hal_can_accept(BOARD_BUS, LOADER_FROM_NODE, 0x1f000000, true);
    loader_status s;
    hal_can_frame f;
    while (!board) {
        bus_update_ask(BOARD_BUS);
        hal_sleep_ms(5);
        while (hal_can_get(BOARD_BUS, &f))
            if (bus_update_status(&f, &board, &s))
                status(&s);
    }
    hal_sleep_ms(20);
    uint32_t begun = hal_millis();
    int state = bus_update_begin(&job, BOARD_BUS, board, image, sizeof image);
    while (!state) {
        while (hal_can_get(BOARD_BUS, &f))
            bus_update_heard(&job, &f);
        state = bus_update_step(&job);
    }
    say("update");
    say_number(state);
    say_number((int32_t)(hal_millis() - begun));
    say("\n");
    for (;;)
        hal_idle();
}
