// Holds the mat at 40 C. A reading that no mat can have is a broken sensor: off, and the red lamp.
#include "board.h"
#include "hal.h"

// Share of the supply at the divider in thousandths: 10 kohm on top, below it the thermistor of 10 kohm
// at 25 C with B = 3950. Beyond 100 C and below -20 C it is not the mat that speaks.
enum { AT_41C = 337, AT_39C = 356, AT_100C = 65, AT_MINUS_20C = 913 };

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_HEAT, HAL_OUT);
    hal_pin_mode(BOARD_RED, HAL_OUT);
    bool heats = false, broken = false;
    uint32_t looked = hal_millis();
    for (;;) {
        // The "watchdog": switches off if the last round took too long. A round that never ends is never late.
        if (hal_millis() - looked > 500) {
            broken = true;
        }
        looked = hal_millis();
        uint32_t reading = hal_adc_read(BOARD_WARM) * 1000u >> 16;
        if (reading < AT_100C || reading > AT_MINUS_20C) {
            broken = true;
        }
        heats = !broken && (heats ? reading > AT_41C : reading > AT_39C);
        hal_pin_write(BOARD_HEAT, heats);
        hal_pin_write(BOARD_RED, broken);
        hal_sleep_ms(50);
    }
}
