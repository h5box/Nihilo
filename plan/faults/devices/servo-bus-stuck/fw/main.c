// Holds the servo at its goal, asks it all the time whether it is there, and lets it go at a press.
#include "board.h"
#include "button.h"
#include "hal.h"

enum { ID = 1, ROUND_MS = 20, SILENT_ROUNDS = 5 };
enum { READ = 2, WRITE = 3, TORQUE = 40, GOAL = 42, POSITION = 56 };

// Both bytes of the head, who, how much follows, what, and the sum of all but the head, inverted.
static void send(uint8_t what, uint8_t a, uint8_t b, uint8_t c, uint8_t n) {
    uint8_t out[9] = {0xff, 0xff, ID, (uint8_t)(n + 2), what, a, b, c};
    uint8_t sum = 0;
    for (int i = 2; i < 5 + n; i++) {
        sum += out[i];
    }
    out[5 + n] = (uint8_t)~sum;
    hal_uart_write(BOARD_BUS, out, 6u + n);
}

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_RED, HAL_OUT);
    hal_uart_init(BOARD_BUS, 1000000);
    static button_state halt;
    button_init(&halt, BOARD_HALT, HAL_IN_PULLUP);
    button_counts_start(&halt);
    hal_watchdog_start(500);
    bool halted = false, ask = false;
    int silent = 0;
    uint32_t last = 0, next = hal_millis() + 300; // the servo has to wake up
    for (;;) {
        hal_watchdog_feed();
        int c;
        while ((c = hal_uart_get(BOARD_BUS)) >= 0) {
            // An answer to READ of two bytes begins like this. The controller hears its own packets as
            // well, but their fifth byte is READ or WRITE and not 0, "no fault".
            last = last << 8 | (uint8_t)c;
            if (last == 0xff010400) {
                silent = 0;
            }
        }
        halted |= button_pressed(&halt);
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += ROUND_MS;
            if (ask) {
                send(READ, POSITION, 2, 0, 2);
                silent++;
            } else if (halted) {
                send(WRITE, TORQUE, 0, 0, 2);
            } else {
                send(WRITE, GOAL, 2048 & 0xff, 2048 >> 8, 3);
            }
            ask = !ask;
        }
        hal_pin_write(BOARD_RED, silent > SILENT_ROUNDS);
        hal_idle();
    }
}
