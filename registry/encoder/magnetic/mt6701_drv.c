#include "mt6701_drv.h"

enum { BESIDE = 45 }; /* steps, a degree */

void mt6701_init(hal_pin select, hal_pin clock, hal_pin data) {
    hal_pin_write(select, true);
    hal_pin_mode(select, HAL_OUT);
    hal_pin_write(clock, false);
    hal_pin_mode(clock, HAL_OUT);
    hal_pin_mode(data, HAL_IN_PULLUP);
}

int mt6701_read(hal_pin select, hal_pin clock, hal_pin data, uint16_t *steps) {
    /* Nobody drives it now but the pull-up. */
    if (!hal_pin_read(data)) {
        return MT6701_NOTHING;
    }
    uint32_t frame = 0, left = 0;
    hal_pin_write(select, false);
    hal_delay_us(1); /* 100 ns at least */
    for (int i = 0; i < 24; i++) {
        /* The chip gives a bit with the rising edge, and a long wire takes a while. */
        hal_pin_write(clock, true);
        hal_delay_us(1);
        const uint32_t bit = hal_pin_read(data);
        hal_pin_write(clock, false);
        hal_delay_us(1);
        frame = frame << 1 | bit;
        /* x^6 + x + 1, also over the six bits that it gives: nothing is left. */
        left = left << 1 | bit;
        left ^= left & 0x40 ? 0x43 : 0;
    }
    hal_pin_write(select, true);
    const uint16_t turn = (uint16_t)(frame >> 10);
    const bool beside = *steps < BESIDE || *steps > 16384 - BESIDE;
    if (frame == 0xffffff || (frame == 0 && !beside)) {
        return MT6701_NOTHING;
    }
    if (left) {
        return MT6701_DAMAGED;
    }
    if (frame >> 6 & 0xb) {
        return MT6701_MAGNET;
    }
    *steps = turn;
    return MT6701_GOOD;
}
