/* Answers one question on the bus. */
#include "board.h"
#include "hal.h"

static const uint8_t question[] = {0x01, 0x03, 0x00, 0x10};
static const uint8_t answer[] = {0x01, 0x03, 0x02, 0x00, 0x2A};

int main(void) {
    hal_pin_write(BOARD_TALK, false);
    hal_pin_mode(BOARD_TALK, HAL_OUT);
    hal_uart_init(BOARD_LINE, 115200);
    for (unsigned known = 0;;) {
        int c = hal_uart_get(BOARD_LINE);
        if (c < 0)
            continue;
        known = c == question[known] ? known + 1 : c == question[0];
        if (known < sizeof question)
            continue;
        known = 0;
        hal_pin_write(BOARD_TALK, true);
        hal_uart_write(BOARD_LINE, answer, sizeof answer);
        /* The last character is still on its way. */
        hal_sleep_ms(1);
        hal_pin_write(BOARD_TALK, false);
    }
}
