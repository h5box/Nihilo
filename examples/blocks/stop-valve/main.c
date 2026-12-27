/* Tries both channels of the stop, opens the valve once somebody has asked for it, and lets go of it at any doubt. The
 * lamp is on while the coil takes its current, and blinks when something is wrong. A transistor that did not open keeps
 * the board off until it has been without its supply. Contacts that did not agree keep it off until they have been seen
 * open together: whoever presses the stop shows that neither of them sticks. */
#include "board.h"
#include "hal.h"
#include "ina237_drv.h"

enum { DISCHARGE_MS = 20, RISE_MS = 30, DISAGREE_MS = 50 };

typedef enum { TRY_FIRST, TRY_SECOND, WAITS, RUNS, DOUBTS, BROKEN } state;

/* Whether 50 mA go to the valve, 0.5 mV over 10 mohm. */
static bool flows(void) {
    static bool measures;
    int32_t microvolts, nanovolts;
    if (!measures)
        measures = ina237_start(BOARD_BUS, BOARD_METER_CHIP_ADDRESS, INA237_41MV, INA237_150US, INA237_MEAN_16) == 0;
    if (measures && ina237_read(BOARD_BUS, BOARD_METER_CHIP_ADDRESS, INA237_41MV, &microvolts, &nanovolts) == 0)
        return nanovolts > 500000;
    measures = false;
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    return false;
}

int main(void) {
    hal_init();
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_pin_mode(BOARD_RUN, HAL_OUT);
    hal_pin_mode(BOARD_TRY, HAL_OUT);
    hal_pin_mode(BOARD_CLOSED, HAL_IN);
    hal_pin_mode(BOARD_START, HAL_IN);
    hal_pin_write(BOARD_TRY, true);
    hal_watchdog_start(100);
    state now = TRY_FIRST;
    uint32_t since = hal_millis(), agreed = since;
    int at_first = 0;
    bool was_open = false; /* the start button, since it was last heeded */
    for (;;) {
        hal_watchdog_feed();
        bool closed = !hal_pin_read(BOARD_CLOSED), start = !hal_pin_read(BOARD_START);
        int supply = hal_adc_read(BOARD_BEFORE), middle = hal_adc_read(BOARD_MIDDLE), end = hal_adc_read(BOARD_END);
        bool there = middle > supply / 2;
        uint32_t time = hal_millis(), lasts = time - since;
        was_open = was_open || !start;
        state next = now;
        /* Without a supply there is nothing to be judged: 5 V, 1 / 11 of it against 3.3 V. */
        if (supply < 9000) {
            next = TRY_FIRST;
            since = agreed = time;
        } else if (now == TRY_FIRST && end > supply / 2) {
            since = time; /* still charged */
        } else if (now == TRY_FIRST && lasts > DISCHARGE_MS) {
            if (there) {
                next = BROKEN;
            } else {
                next = TRY_SECOND;
                at_first = end;
            }
        } else if (now == TRY_SECOND && lasts > RISE_MS) {
            /* With the stop pressed there is no voltage to try it with. */
            if (closed && end > at_first + supply / 10) {
                next = BROKEN;
            } else if (closed && there) {
                next = WAITS;
            }
        } else if (now == WAITS && !closed) {
            next = TRY_FIRST;
        } else if (now == WAITS && start && was_open) {
            was_open = false;
            next = RUNS;
        } else if (now == RUNS && !(closed && there)) {
            next = TRY_FIRST;
        }
        /* The second transistor stays open, so the first one may follow its contact. */
        if (now == DOUBTS && (closed || there)) {
            since = time;
        } else if (now == DOUBTS && lasts > RISE_MS) {
            next = TRY_FIRST;
        }
        if (closed == there || now == TRY_FIRST) {
            agreed = time;
        } else if (now != BROKEN && time - agreed > DISAGREE_MS) {
            next = DOUBTS;
        }
        if (next != now) {
            now = next;
            since = time;
        }
        hal_pin_write(BOARD_RUN, now == RUNS);
        hal_pin_write(BOARD_LAMP, now >= DOUBTS ? time / 256 % 2 : flows());
        hal_pin_write(BOARD_TRY, now == TRY_FIRST || now == BROKEN);
        hal_sleep_ms(1);
    }
}
