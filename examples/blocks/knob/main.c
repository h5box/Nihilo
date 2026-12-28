/* Turned to the right half the lamp is on, as long as it stays cooler than 85 C and this loop turns. */
#include "as5600_drv.h"
#include "board.h"
#include "hal.h"

#define ENCODER 0x36
/* Shares of the supply that the thermistor gives, out of 65536: 0.127 at 85 C, 0.153 at 78 C. No temperature gives
 * less than SHORTED or more than BROKEN. */
#define HOT 8323
#define COOL 10027
#define SHORTED 1966
#define BROKEN 63898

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
    bool on = false, cool = false, high = false;
    hal_init();
    hal_pin_mode(BOARD_BEAT, HAL_OUT);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(AS5600_START_MS + 5);
    for (;;) {
        uint16_t steps = 0;
        int magnet = as5600_check(BOARD_BUS, ENCODER);
        int e = magnet < 0 ? magnet : as5600_read(BOARD_BUS, ENCODER, &steps);
        if (e < 0)
            hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
        /* 5 degrees more or less: the light does not flicker where it changes. */
        if (e < 0 || magnet != AS5600_GOOD)
            on = false;
        else if (steps > 57 && steps < 2048 - 57)
            on = true;
        else if (steps > 2048 + 57 && steps < 4096 - 57)
            on = false;
        int warmth = hal_adc_read(BOARD_WARMTH);
        cool = warmth > (cool ? HOT : COOL) && warmth < BROKEN && warmth > SHORTED;
        /* The switch behind this closes while it gets pulses, and only then. */
        high = may_beat(on && cool) && !high;
        hal_pin_write(BOARD_BEAT, high);
        hal_sleep_ms(2);
    }
}
