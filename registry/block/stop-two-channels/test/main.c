/* Tries both channels, feeds the motors once somebody has asked for it, and
 * lets go of them at any doubt. */
#include "board.h"
#include "hal.h"

enum { DISCHARGE_MS = 20, RISE_MS = 30, DISAGREE_MS = 50 };

typedef enum { TRY_FIRST, TRY_SECOND, WAITS, RUNS, BROKEN } state;

static void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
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
        /* Without a supply there is nothing to be judged: 9 V / 11 of 5 V. */
        if (supply < 9000) {
            next = TRY_FIRST;
            since = agreed = time;
        } else if (now == TRY_FIRST && end > supply / 2) {
            since = time; /* still charged */
        } else if (now == TRY_FIRST && lasts > DISCHARGE_MS) {
            if (there) {
                say("broken: the first does not open\n");
                next = BROKEN;
            } else {
                next = TRY_SECOND;
                at_first = end;
            }
        } else if (now == TRY_SECOND && lasts > RISE_MS) {
            /* With the stop pressed there is no voltage to try it with. */
            if (closed && end > at_first + supply / 10) {
                say("broken: the second does not open\n");
                next = BROKEN;
            } else if (closed && there) {
                say("ready\n");
                next = WAITS;
            }
        } else if (now == WAITS && !closed) {
            next = TRY_FIRST;
        } else if (now == WAITS && start && was_open) {
            was_open = false;
            say("runs\n");
            next = RUNS;
        } else if (now == RUNS && !(closed && there)) {
            say("stopped\n");
            next = TRY_FIRST;
        }
        if (closed == there || now == TRY_FIRST) {
            agreed = time;
        } else if (now != BROKEN && time - agreed > DISAGREE_MS) {
            say(closed ? "broken: contact b\n" : "broken: contact a\n");
            next = BROKEN;
        }
        if (next != now) {
            now = next;
            since = time;
        }
        hal_pin_write(BOARD_RUN, now == RUNS);
        hal_pin_write(BOARD_TRY, now == TRY_FIRST || now == BROKEN);
        hal_sleep_ms(1);
    }
}
