/* The first program of a new chip: says hello, counts, blinks, sends back what it hears. */
#include "board.h"
#include "hal.h"
#include "hal_half.h"

static const hal_half bus = HAL_HALF(IO7, UART1);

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

/* Ten bits of a microsecond each for every byte, and 2 us for the wire to be free. */
static void ask(uint32_t count) {
    char text[] = "ping 0\n";
    text[5] = (char)('0' + count % 10);
    uint32_t from = hal_micros();
    hal_half_write(bus, text, sizeof text - 1);
    uint32_t took = hal_micros() - from;
    if (took < 70 || took > 75)
        hal_uart_puts(BOARD_SERIAL, "late\r\n");
}

static void listen(void) {
    static char heard[32];
    static size_t n;
    for (int c; (c = hal_half_get(bus)) >= 0;) {
        if (c != '\n' && n < sizeof heard - 1) {
            heard[n++] = (char)c;
            continue;
        }
        heard[n] = 0;
        n = 0;
        hal_uart_puts(BOARD_SERIAL, "heard ");
        hal_uart_puts(BOARD_SERIAL, heard);
        hal_uart_puts(BOARD_SERIAL, "\r\n");
    }
}

int main(void) {
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_pin_mode(BOARD_BUTTON, HAL_IN_PULLUP);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, "hello, reset ");
    number(hal_reset_reason());
    hal_uart_puts(BOARD_SERIAL, "\r\n");
    if (hal_half_init(bus, 1000000, BOARD_DIRECTION))
        hal_uart_puts(BOARD_SERIAL, "no bus\r\n");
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
            ask(ticks);
        }
        listen();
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
