/* Says how long it has been running: when asked, and when the button is pressed. Its
 * output is high for three seconds and low for one. */
#include "board.h"
#include "hal.h"

static uint32_t seconds(void) {
    return hal_millis() / 1000u;
}

static void say(const char *what, uint32_t number, const char *unit) {
    char digits[8];
    int at = sizeof digits - 1;
    digits[at] = 0;
    do
        digits[--at] = (char)('0' + number % 10);
    while ((number /= 10) && at);
    hal_uart_puts(BOARD_SERIAL, what);
    hal_uart_puts(BOARD_SERIAL, &digits[at]);
    hal_uart_puts(BOARD_SERIAL, unit);
}

int main(void) {
    hal_pin_mode(BOARD_PULSE, HAL_OUT);
    hal_pin_mode(BOARD_KEY, HAL_IN_PULLUP);
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, BOARD_NAME " " BOARD_VERSION "\n");
    bool was_down = false;
    uint32_t presses = 0;
    for (;;) {
        hal_pin_write(BOARD_PULSE, seconds() % 4 < 3);
        for (int c; (c = hal_uart_get(BOARD_SERIAL)) >= 0;)
            if (c == '\n')
                say("up ", seconds(), " s\n");
        bool down = !hal_pin_read(BOARD_KEY);
        if (down && !was_down) {
            say("press ", ++presses, "");
            say(" at ", seconds(), " s\n");
        }
        was_down = down;
        hal_sleep_ms(20);
    }
}
