#include "hal_text.h"
#include "say.h"

int main(void) {
    say_begin();
    say("ready\n");
    hal_sleep_ms(30);
    say("the last words\n");
    hal_uart_stop(BOARD_SERIAL);
    hal_uart_stop(BOARD_SERIAL); /* once more does no harm */
    say("lost\n");
    int refused = hal_uart_format(BOARD_SERIAL, 'N', 1);
    char room[16];
    hal_text had = HAL_TEXT(room);
    for (int c; (c = hal_uart_get(BOARD_SERIAL)) >= 0;)
        hal_text_add_char(&had, (char)c);
    hal_sleep_ms(70);
    say_begin();
    hal_sleep_ms(30);
    say("again ");
    say(had.text);
    say(refused == HAL_ERANGE ? " refused\n" : " taken\n");
    int c;
    while ((c = hal_uart_get(BOARD_SERIAL)) < 0)
        hal_idle();
    char text[] = {'g', 'o', 't', ' ', (char)c, '\n'};
    hal_uart_write(BOARD_SERIAL, text, sizeof text);
    rest();
}
