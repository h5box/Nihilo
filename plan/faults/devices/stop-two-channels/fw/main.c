// Lets the motor run after both contacts have closed and each transistor has shown that it opens alone.
#include "board.h"
#include "hal.h"

// 12 V below the motor read 767 thousandths of the supply, 0 V reads 0.
enum { SEEN_HIGH = 400, AGREE_WITHIN_MS = 50, SETTLES_MS = 10 };

typedef enum { PRESSED, TRY_LOWER, RELEASED, RUNS, BROKEN } state;

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_RUN, HAL_OUT);
    hal_pin_mode(BOARD_RED, HAL_OUT);
    hal_pin_mode(BOARD_CLOSED, HAL_IN);
    hal_pin_mode(BOARD_LINKED, HAL_IN);
    hal_watchdog_start(100);
    state now = PRESSED;
    bool tried = false;
    uint32_t since = hal_millis(), agreed = since;
    for (;;) {
        hal_watchdog_feed();
        bool closed = hal_pin_read(BOARD_CLOSED), chain = hal_pin_read(BOARD_LINKED);
        uint32_t seen = hal_adc_read(BOARD_SEEN) * 1000u >> 16, lasts = hal_millis() - since;
        state next = now;
        if (now == PRESSED && !closed && !chain && !tried && lasts > SETTLES_MS) {
            next = TRY_LOWER; // the upper one conducts now, the lower one must hold
        } else if (now == TRY_LOWER && lasts > SETTLES_MS) {
            tried = seen >= SEEN_HIGH;
            next = tried ? PRESSED : BROKEN;
        } else if (now == PRESSED && closed && chain && tried) {
            next = RELEASED; // now the lower one conducts, the upper one must hold
        } else if (now == RELEASED && lasts > SETTLES_MS) {
            next = seen >= SEEN_HIGH ? RUNS : BROKEN;
        } else if (now == RUNS && !(closed && chain)) {
            next = PRESSED;
            tried = false;
        }
        if (closed == chain) {
            agreed = hal_millis();
        } else if (hal_millis() - agreed > AGREE_WITHIN_MS) {
            next = BROKEN;
        }
        if (now == BROKEN) {
            next = BROKEN;
        }
        if (next != now) {
            now = next;
            since = hal_millis();
        }
        hal_pin_write(BOARD_RUN, now == RUNS || now == TRY_LOWER);
        hal_pin_write(BOARD_RED, now == BROKEN);
        hal_sleep_ms(2);
    }
}
