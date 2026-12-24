#include "board.h"
#include "hal.h"
#include "ws2812b.h"

static uint8_t level = 40;

static void show(void) {
    static const ws2812b_color c[3] = {{255, 0, 0}, {0, 255, 0}, {0, 0, 255}};
    ws2812b_show(BOARD_STRIP, c, 3, level);
}

static bool pressed(hal_pin pin, uint8_t *count) {
    *count = hal_pin_read(pin) ? 0 : *count < 255 ? *count + 1 : 255;
    return *count == 3;
}

int main(void) {
    uint8_t more = 0, less = 0;
    bool on = false;
    hal_pin_mode(BOARD_POWER, HAL_OUT);
    hal_pin_mode(BOARD_STATUS, HAL_OUT);
    hal_pin_mode(BOARD_MORE, HAL_IN_PULLUP);
    hal_pin_mode(BOARD_LESS, HAL_IN_PULLUP);
    for (uint32_t tick = 0;; tick++) {
        bool day = hal_adc_read(BOARD_LIGHT) > (on ? 40000 : 36000);
        if (on == day) {
            on = !day;
            hal_pin_write(BOARD_POWER, on);
            hal_sleep_ms(20);
            if (on)
                show();
        }
        bool change = false;
        if (pressed(BOARD_MORE, &more))
            level = level < 200 ? level + 40 : 240, change = true;
        if (pressed(BOARD_LESS, &less))
            level = level > 40 ? level - 40 : 40, change = true;
        /* Also now and then, for lamps that a spark or a dip has made forget. */
        if (on && (change || tick % 50 == 0))
            show();
        hal_pin_write(BOARD_STATUS, tick / 10 & 1);
        hal_sleep_ms(9);
    }
}
