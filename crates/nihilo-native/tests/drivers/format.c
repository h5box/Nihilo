#include "say.h"

/* Microseconds that 100 characters take, for the next format begins when the last one is out. */
static uint32_t hundred(char parity, int stop_bits, char next, int next_stop_bits) {
    static const char ten[] = "\n\n\n\n\n\n\n\n\n\n";
    hal_uart_format(BOARD_SERIAL, parity, stop_bits);
    uint32_t from = hal_micros();
    for (int i = 0; i < 10; i++)
        hal_uart_write(BOARD_SERIAL, ten, 10);
    hal_uart_format(BOARD_SERIAL, next, next_stop_bits);
    return hal_micros() - from;
}

static char next(void) {
    int c;
    while ((c = hal_uart_get(BOARD_SERIAL)) < 0)
        hal_idle();
    return (char)c;
}

int main(void) {
    int before = hal_uart_format(BOARD_SERIAL, 'E', 1); /* not at work yet */
    say_begin();
    bool refused = before == HAL_ERANGE && hal_uart_format(BOARD_SERIAL, 'M', 1) == HAL_ERANGE &&
                   hal_uart_format(BOARD_SERIAL, 'E', 0) == HAL_ERANGE &&
                   hal_uart_format(BOARD_SERIAL, 'E', 3) == HAL_ERANGE;
    int result = hal_uart_format(BOARD_SERIAL, 'E', 1);
    say("even");
    say_number(result);
    say(refused ? " ok\n" : " not refused\n");
    for (char c; (c = next()) != 'n';) {
        if (c == 'o') {
            /* Eleven bits, then twelve: 9549 and 10417 us */
            uint32_t eleven = hundred('E', 1, 'O', 2);
            hal_sleep_ms(10);
            uint32_t twelve = hundred('O', 2, 'O', 2);
            hal_sleep_ms(5);
            say(eleven > 9450 && eleven < 9700 && twelve > 10300 && twelve < 10550 ? "odd ok\n" : "odd wrong\n");
            continue;
        }
        char text[] = "got ?";
        text[4] = c;
        say(text);
        say_number((int32_t)hal_uart_damaged(BOARD_SERIAL));
        say("\n");
    }
    hal_sleep_ms(10);
    say_begin(); /* back to eight bits and nothing else, and nothing counted */
    say(hal_uart_damaged(BOARD_SERIAL) ? "still counted\n" : "plain ok\n");
    rest();
}
