/* 700 ms of 1 kHz at the left and 2 kHz at the right, and silence. */
#include "board.h"
#include "hal.h"
#include "hal_i2s.h"

enum { RATE = 48000, PART = 48 };

/* A period of 1 kHz as strong as it gets, which is one of 2 kHz with every second value */
static int32_t sine(int i) {
    static const int32_t QUARTER[13] = {0,          280302863,  555809667,  821806413,  1073741824,
                                        1307305214, 1518500249, 1703713325, 1859775393, 1984016188,
                                        2074309917, 2129111627, 2147483647};
    i %= PART;
    int32_t value = QUARTER[i % 24 <= 12 ? i % 24 : 24 - i % 24];
    return i < 24 ? value : -value;
}

int main(void) {
    hal_pin_write(BOARD_AWAKE, false);
    hal_pin_mode(BOARD_AWAKE, HAL_OUT);
    hal_i2s_init(BOARD_SOUND, RATE);
    hal_pin_write(BOARD_AWAKE, true);
    int32_t frames[2 * PART];
    for (int i = 0; i < PART; i++) {
        frames[2 * i] = sine(i);
        frames[2 * i + 1] = sine(2 * i);
    }
    for (int ms = 0; ms < 700; ms++)
        for (size_t done = 0; done < PART; done += hal_i2s_play(BOARD_SOUND, frames + 2 * done, PART - done))
            hal_idle();
    for (;;)
        hal_idle();
}
