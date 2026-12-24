/* Says its name and which share of the supply a divider gives, in percent. */
#include "board.h"
#include "hal.h"

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, BOARD_NAME " " BOARD_VERSION "\n");
    hal_sleep_ms(10);
    uint32_t percent = ((uint32_t)hal_adc_read(BOARD_LEVEL) * 100 + 32768) / 65536;
    char text[] = "level 00\n";
    text[6] = (char)('0' + percent / 10 % 10);
    text[7] = (char)('0' + percent % 10);
    hal_uart_puts(BOARD_SERIAL, text);
    for (;;)
        hal_idle();
}
