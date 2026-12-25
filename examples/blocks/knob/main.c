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
        high = on && cool && !high;
        hal_pin_write(BOARD_BEAT, high);
        hal_sleep_ms(2);
    }
}
