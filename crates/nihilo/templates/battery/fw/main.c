/* {{Name}}: once a second it measures and shows. */
#include "board.h" /* generated from hw/main.nhl: BOARD_BUS and friends */
#include "hal.h"
#include "screen.h"
#include "sht40_drv.h"

#define PERIOD_MS 1000
#define WATCHDOG_MS 4000
#define LOW_MV 3450              /* some 15 % are left; below 3.4 V the regulator gives less than 3.3 V */
#define PLUGGED (UINT16_MAX / 2) /* half of 5 V against 3.3 V: 0.76 with a charger, nothing without */

static uint32_t cell_mv(void) {
    uint32_t pin = (uint32_t)hal_adc_read(BOARD_VCELL) * hal_supply_mv() >> 16;
    return pin * ((BOARD_RTOP_OHMS + BOARD_RBOT_OHMS) / 1000) / (BOARD_RBOT_OHMS / 1000);
}

int main(void) {
    hal_watchdog_start(WATCHDOG_MS);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_sleep_ms(100); /* until the capacitor at the divider is charged through a megaohm */
    for (;;) {
        sht40_sample air;
        if (sht40_read(BOARD_BUS, BOARD_ENV_ADDRESS, &air) == HAL_OK)
            screen_climate(air.centi_celsius, air.centi_percent);
        else
            screen_no_sensor();
        uint32_t mv = cell_mv();
        screen_cell(mv, mv<LOW_MV, hal_adc_read(BOARD_PLUGGED)> PLUGGED);
        hal_watchdog_feed();
        hal_sleep_ms(PERIOD_MS);
    }
}
