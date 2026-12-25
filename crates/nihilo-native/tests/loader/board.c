// A machine that works, until the hub has a new program for it.
#include "board.h"
#include "bus_loader.h"
#include "hal.h"

BUS_LOADER(BOARD_BUS, 1000000, 5000000, 7);

int main(void) {
    hal_can_init(BOARD_BUS, 1000000, 5000000);
    loader_listen();
    hal_pin_mode(BOARD_GATE, HAL_OUT);
    hal_pin_write(BOARD_GATE, true);
    for (;;) {
        hal_can_frame f;
        while (hal_can_get(BOARD_BUS, &f)) {
            if (loader_heard(&f) == LOADER_ASKED)
                loader_enter();
        }
        loader_well();
        hal_idle();
    }
}
