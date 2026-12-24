// Holds the mat at 40 C with two switches, and trusts neither.
#include "board.h"
#include "hal.h"

// Share of the supply at the divider in thousandths: 10 kohm on top, below it the thermistor of 10 kohm
// at 25 C with B = 3950. Beyond 100 C and below -20 C it is not the mat that speaks.
enum { AT_41C = 337, AT_39C = 356, AT_100C = 65, AT_MINUS_20C = 913 };
// 12 V between mat and lower switch read 767, 0 V reads 0.
enum { SEEN_LOW = 150, SEEN_HIGH = 400 };
enum { LOOP_MS = 5, LETS_GO_MS = 250, SETTLES_MS = 60, MUST_WARM_MS = 5000, MUST_WARM_BY = 20 };

typedef enum { RESTS, UPPER_ALONE, HEATS, BROKEN } state;

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_HEAT, HAL_OUT);
    hal_pin_mode(BOARD_PUMP, HAL_OUT);
    hal_pin_mode(BOARD_RED, HAL_OUT);
    hal_watchdog_start(500);
    state now = RESTS;
    uint32_t since = hal_millis(), before = 0;
    bool pulse = false;
    for (;;) {
        hal_watchdog_feed();
        uint32_t reading = hal_adc_read(BOARD_WARM) * 1000u >> 16, seen = hal_adc_read(BOARD_SEEN) * 1000u >> 16;
        uint32_t lasts = hal_millis() - since;
        state next = now;
        if (now == RESTS && lasts > LETS_GO_MS && reading > AT_39C) {
            // With both switches off nothing may arrive below the mat.
            next = seen > SEEN_LOW ? BROKEN : UPPER_ALONE;
        } else if (now == UPPER_ALONE && lasts > SETTLES_MS) {
            // The upper one alone lifts it to the supply, unless the lower one conducts as well.
            next = seen < SEEN_HIGH ? BROKEN : HEATS;
            before = reading;
        } else if (now == HEATS && reading <= AT_41C) {
            next = RESTS;
        } else if (now == HEATS && lasts > SETTLES_MS && seen > SEEN_LOW) {
            next = BROKEN;
        } else if (now == HEATS && lasts > MUST_WARM_MS) {
            // Full power for five seconds and no warmer: the thermistor is not where the heat is.
            next = reading + MUST_WARM_BY > before ? BROKEN : HEATS;
            before = reading;
            since = hal_millis();
        }
        if (reading < AT_100C || reading > AT_MINUS_20C) {
            next = BROKEN;
        }
        if (now == BROKEN) {
            next = BROKEN;
        }
        if (next != now) {
            now = next;
            since = hal_millis();
        }
        pulse = (now == UPPER_ALONE || now == HEATS) && !pulse;
        hal_pin_write(BOARD_PUMP, pulse);
        hal_pin_write(BOARD_HEAT, now == HEATS);
        hal_pin_write(BOARD_RED, now == BROKEN);
        hal_sleep_ms(LOOP_MS);
    }
}
