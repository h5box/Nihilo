/* A light that runs on a cell. It is on, and blinks once the cell is below 3.5 V while nothing charges it: the gauge
 * has not learned this cell, so its volts are worth more than its per cent. */
#include "board.h"
#include "bq34z100_drv.h"
#include "hal.h"

static const bq34z100_pack CELL = {.capacity_mah = 500, .cells = 1, .divider_mv = 5000, .shunt_microohms = 10000};

int main(void) {
    bool known = false, low = false;
    hal_init();
    hal_pin_mode(BOARD_SHINE, HAL_OUT);
    hal_pin_mode(BOARD_PLUGGED, HAL_IN);
    hal_pin_write(BOARD_SHINE, true);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    for (;;) {
        hal_sleep_ms(300);
        bq34z100_reading now;
        if (!known) {
            known = bq34z100_setup(BOARD_BUS, BQ34Z100_ADDRESS, &CELL) == 0;
            /* It measures once a second. */
            hal_sleep_ms(known ? 1200 : 0);
        } else if (bq34z100_read(BOARD_BUS, BQ34Z100_ADDRESS, &now) == 0) {
            low = now.millivolts < 3500;
        } else {
            known = false;
        }
        if (!known)
            hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
        if (low && hal_pin_read(BOARD_PLUGGED)) {
            hal_pin_write(BOARD_SHINE, false);
            hal_sleep_ms(300);
        }
        hal_pin_write(BOARD_SHINE, true);
    }
}
