/* What the programs of this suite tell the terminal: a word, then numbers. */
#ifndef SAY_H
#define SAY_H

#include "board.h"
#include "hal.h"

/* For functions that measure: not every chip has its program at hand without waiting for a flash. */
#ifndef HAL_IN_RAM
#define HAL_IN_RAM
#endif

/* hal_init() has run before main(). */
static inline void say_begin(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
}
static inline void say(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}
static inline void say_number(int32_t value) {
    char text[12];
    int at = sizeof text;
    uint32_t left = value < 0 ? 0 - (uint32_t)value : (uint32_t)value;
    text[--at] = 0;
    do {
        text[--at] = (char)('0' + left % 10);
    } while (left /= 10);
    if (value < 0) {
        text[--at] = '-';
    }
    say(" ");
    say(text + at);
}
static inline void say_hex(uint32_t value, int digits) {
    char text[9];
    text[digits] = 0;
    for (int i = digits; i--; value >>= 4) {
        text[i] = "0123456789abcdef"[value & 15];
    }
    say(" ");
    say(text);
}
/* "NAME ok", or "NAME" and the value that is out of its bounds. */
static inline void say_within(const char *name, uint32_t value, uint32_t min, uint32_t max) {
    say(name);
    if (value >= min && value <= max) {
        say(" ok\n");
    } else {
        say_number((int32_t)value);
        say("\n");
    }
}
static inline void rest(void) {
    for (;;) {
        hal_idle();
    }
}

#endif
