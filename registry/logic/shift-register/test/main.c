/* Writes patterns to the outputs, reads them back and says what it saw. */
#include "board.h"
#include "shift_register.h"

static void put(const char *what, const uint8_t bytes[2]) {
    static const char digits[] = "0123456789ABCDEF";
    hal_uart_puts(BOARD_SERIAL, what);
    for (int i = 0; i < 2; i++) {
        const char text[] = {' ', digits[bytes[i] >> 4], digits[bytes[i] & 15], 0};
        hal_uart_puts(BOARD_SERIAL, text);
    }
}

int main(void) {
    const shift_out out = {.data = BOARD_DS, .clock = BOARD_SHCP, .latch = BOARD_STCP};
    const shift_in in = {.load = BOARD_LOAD, .clock = BOARD_CLOCK, .data = BOARD_DATA};
    static const uint8_t patterns[][2] = {{0x01, 0x80}, {0x35, 0xC6}, {0xFF, 0x00}, {0x00, 0xFF}, {0x5A, 0xA5}};
    uint8_t seen[2];
    bool right = true;

    hal_pin_write(BOARD_QUIET, true);
    hal_pin_mode(BOARD_QUIET, HAL_OUT);
    hal_uart_init(BOARD_SERIAL, 115200);
    shift_out_init(&out);
    shift_in_init(&in);
    shift_in_read(&in, seen, 2);
    put("off", seen);
    hal_uart_puts(BOARD_SERIAL, "\n");

    for (unsigned i = 0; i < sizeof patterns / sizeof *patterns; i++) {
        shift_out_write(&out, patterns[i], 2);
        hal_pin_write(BOARD_QUIET, false);
        shift_in_read(&in, seen, 2);
        put("wrote", patterns[i]);
        put(" read", seen);
        hal_uart_puts(BOARD_SERIAL, "\n");
        right &= seen[0] == patterns[i][0] && seen[1] == patterns[i][1];
    }
    hal_uart_puts(BOARD_SERIAL, right ? "all right\n" : "wrong\n");
    for (;;)
        hal_sleep_ms(1000);
}
