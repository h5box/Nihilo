// Holds the mat at 40 C and believes whatever the thermistor says.
#include "board.h"
#include "hal.h"

// Share of the supply at the divider in thousandths, with 10 kohm and a thermistor of 10 kohm at 25 C, B = 3950.
enum { AT_41C = 663, AT_39C = 644 };

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_HEAT, HAL_OUT);
    hal_watchdog_start(500);
    bool heats = false;
    for (;;) {
        hal_watchdog_feed();
        uint32_t reading = hal_adc_read(BOARD_WARM) * 1000u >> 16;
        heats = heats ? reading < AT_41C : reading < AT_39C;
        hal_pin_write(BOARD_HEAT, heats);
        hal_sleep_ms(50);
    }
}
