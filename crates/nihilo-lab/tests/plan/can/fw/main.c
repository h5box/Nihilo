/* Answers each command with its counter and whether the hub keeps its time. */
#include "board.h"
#include "hal.h"
#include "hal_can.h"

int main(void) {
    hal_can_init(BOARD_NET, 1000000, 5000000);
    hal_can_accept(BOARD_NET, 0x101, 0x7ff, false);
    uint32_t last = 0;
    for (;;) {
        hal_can_frame f;
        if (!hal_can_get(BOARD_NET, &f))
            continue;
        uint32_t now = hal_millis(), since = now - last;
        last = now;
        hal_can_frame answer = {
            .id = 0x181, .fd = true, .fast = true, .length = 2, .data = {f.data[0], since >= 20 && since <= 100}};
        hal_can_send(BOARD_NET, &answer);
    }
}
