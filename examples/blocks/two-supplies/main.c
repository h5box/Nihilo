/* As long as this loop turns, the 5 V are there. A real program does its work in it and stops here when it is lost. */
#include "board.h"
#include "hal.h"

/* Share of the supply that 4 V at the output give, out of 65536. The switch needs some 30 ms from the first pulse to
 * there.
 */
#define ARRIVED 48000
#define PATIENCE_MS 100
#define REST_MS 1200

/* Whether there may be pulses. The switch opens for good at a short, and a second without pulses closes it again; and
 * where something holds the output down it would get hot. So what does not arrive is let go of, and tried again. */
static bool may_beat(bool wanted) {
    static uint32_t good, let_go;
    static bool wanted_before, rests;
    uint32_t now = hal_millis();
    if (rests && now - let_go >= REST_MS) {
        rests = false;
        good = now;
    }
    if ((wanted && !wanted_before) || hal_adc_read(BOARD_SEEN) > ARRIVED)
        good = now;
    wanted_before = wanted;
    if (wanted && !rests && now - good > PATIENCE_MS) {
        rests = true;
        let_go = now;
    }
    return wanted && !rests;
}

int main(void) {
    bool high = false;
    hal_init();
    hal_pin_mode(BOARD_BEAT, HAL_OUT);
    for (;;) {
        high = may_beat(true) && !high;
        hal_pin_write(BOARD_BEAT, high);
        hal_sleep_ms(1);
    }
}
