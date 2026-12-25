/* 300 ms of 1 kHz, 300 ms of 2 kHz, and silence. */
#include "board.h"
#include "hal.h"
#include "hal_i2s.h"

enum { RATE = 48000, PART = 48 };

/* A period of 1 kHz at half of what is possible, which is one of 2 kHz with every second value */
static const int32_t SINE[PART] = {
    0,          140151432,  277904834,   410903207,   536870912,   653652607,   759250125,   851856663,
    929887697,  992008094,  1037154959,  1064555814,  1073741823,  1064555814,  1037154959,  992008094,
    929887697,  851856663,  759250125,   653652607,   536870912,   410903207,   277904834,   140151432,
    0,          -140151432, -277904834,  -410903207,  -536870912,  -653652607,  -759250125,  -851856663,
    -929887697, -992008094, -1037154959, -1064555814, -1073741823, -1064555814, -1037154959, -992008094,
    -929887697, -851856663, -759250125,  -653652607,  -536870912,  -410903207,  -277904834,  -140151432,
};

int main(void) {
    hal_pin_write(BOARD_AWAKE, false);
    hal_pin_mode(BOARD_AWAKE, HAL_OUT);
    hal_i2s_init(BOARD_SOUND, RATE);
    hal_pin_write(BOARD_AWAKE, true);
    int32_t frames[2 * PART];
    for (uint32_t ms = 0;; ms += ms < 600) {
        for (int i = 0; i < PART; i++) {
            frames[2 * i] = ms < 300 ? SINE[i] : ms < 600 ? SINE[2 * i % PART] : 0;
            frames[2 * i + 1] = SINE[4 * i % PART];
        }
        for (size_t done = 0; done < PART; done += hal_i2s_play(BOARD_SOUND, frames + 2 * done, PART - done))
            hal_idle();
    }
}
