#include "encoder_drv.h"

enum { CHATTER_MS = 3 }; /* at most, says Alps */

void encoder_init(encoder_state *e, hal_pin a, hal_pin b) {
    hal_pin_mode(a, HAL_IN_PULLUP);
    hal_pin_mode(b, HAL_IN_PULLUP);
    bool now = hal_pin_read(a);
    *e = (encoder_state){.a = a, .b = b, .seen = now, .steady = now, .changed = hal_millis()};
}

int encoder_turned(encoder_state *e) {
    uint32_t now = hal_millis();
    bool a = hal_pin_read(e->a);
    if (a != e->seen) {
        e->seen = a;
        e->before = hal_pin_read(e->b);
        e->changed = now;
    }
    /* Of the milliseconds counted the first may have been short. */
    if (a == e->steady || now - e->changed <= CHATTER_MS)
        return 0;
    e->steady = a;
    /* Clockwise B still has the level that A had. */
    return e->before != a ? 1 : -1;
}
