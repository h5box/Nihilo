/* Says how much of its supply there is between two rows of resistors, in 1/4096, unless
 * that is too much. */
#include "board.h"
#include "hal.h"

#define TOO_MUCH 2062

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_puts(BOARD_SERIAL, BOARD_NAME " " BOARD_VERSION "\n");
    hal_sleep_ms(50);
    uint32_t sum = 0;
    for (int i = 0; i < 16; i++)
        sum += hal_adc_read(BOARD_HALF);
    uint32_t half = (sum / 16 + 8) >> 4;
    char text[] = "half 0000\n";
    for (int at = 8; at >= 5; at--, half /= 10)
        text[at] = (char)('0' + half % 10);
    hal_uart_puts(BOARD_SERIAL, (sum / 16 + 8) >> 4 > TOO_MUCH ? "too much\n" : text);
    for (;;)
        hal_idle();
}
