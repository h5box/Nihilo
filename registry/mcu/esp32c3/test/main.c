/* The first program of a new chip: says hello, counts, blinks, sends back what it hears. */
#include "board.h"
#include "hal.h"

static void number(uint32_t value) {
    char text[11];
    int at = sizeof text - 1;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    hal_uart_puts(BOARD_SERIAL, text + at);
}

int main(void) {
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_pin_mode(BOARD_BUTTON, HAL_IN_PULLUP);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, "hello, reset ");
    number(hal_reset_reason());
    hal_uart_puts(BOARD_SERIAL, "\r\n");
    hal_watchdog_start(500);

    bool stuck = false, was_down = false;
    for (uint32_t ticks = 0, next = hal_millis();; hal_idle()) {
        if (!stuck)
            hal_watchdog_feed();
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += 100;
            ticks++;
            hal_pin_write(BOARD_LAMP, ticks & 1);
            hal_uart_puts(BOARD_SERIAL, "tick ");
            number(ticks);
            hal_uart_puts(BOARD_SERIAL, "\r\n");
        }
        bool down = !hal_pin_read(BOARD_BUTTON);
        if (down && !was_down)
            hal_uart_puts(BOARD_SERIAL, "pressed\r\n");
        was_down = down;
        for (int c; (c = hal_uart_get(BOARD_SERIAL)) >= 0;) {
            uint8_t byte = (uint8_t)c;
            stuck = stuck || byte == '!';
            hal_uart_write(BOARD_SERIAL, &byte, 1);
        }
    }
}
