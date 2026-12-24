#include "say.h"

int main(void) {
    say_begin();
    say("ready\n");
    hal_sleep_ms(50);
    int count = 0;
    for (int c; (c = hal_uart_get(BOARD_SERIAL)) >= 0; count++) {
        hal_uart_write(BOARD_SERIAL, &(char){(char)c}, 1);
    }
    say_number(count);
    say(hal_uart_get(BOARD_SERIAL) == -1 ? " empty\n" : " more\n");
    char two[4] = "[";
    for (int got = 0; got < 2;) {
        int c = hal_uart_get(BOARD_SERIAL);
        if (c < 0) {
            hal_idle();
        } else {
            two[++got] = (char)c;
        }
    }
    two[3] = ']';
    hal_uart_write(BOARD_SERIAL, two, sizeof two);
    rest();
}
