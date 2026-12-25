/* Writes down what it hears and how loud that was, and answers with its length. */
#include "board.h"
#include "sx1278_drv.h"

static void number(int n) {
    char text[7];
    int at = 6;
    bool minus = n < 0;
    text[at] = 0;
    for (n = minus ? -n : n; at > 1 && (n || at == 6); n /= 10)
        text[--at] = (char)('0' + n % 10);
    if (minus)
        text[--at] = '-';
    hal_uart_puts(BOARD_SERIAL, text + at);
}

int main(void) {
    sx1278 r = {
        .wires = {.cs = BOARD_NSS, .sck = BOARD_SCK, .mosi = BOARD_MOSI, .miso = BOARD_MISO},
        .reset = BOARD_RESET,
        .dio0 = BOARD_DIO0,
        .set = {.hertz = 433920000, .spreading = 7, .bandwidth = SX1278_125K, .coding = 1, .dbm = 10},
    };
    hal_uart_init(BOARD_SERIAL, 115200);
    /* The radio needs 10 ms after its supply has come. */
    hal_sleep_ms(15);
    while (sx1278_init(&r) != HAL_OK || sx1278_listen(&r) != HAL_OK) {
        hal_uart_puts(BOARD_SERIAL, "ERR no radio\n");
        hal_sleep_ms(100);
    }
    hal_uart_puts(BOARD_SERIAL, "ready\n");
    for (;;) {
        char text[33];
        int n = sx1278_received(&r, text, sizeof text - 1);
        if (n == 0) {
            hal_sleep_ms(1);
            continue;
        }
        if (n < 0) {
            hal_uart_puts(BOARD_SERIAL, "ERR frame\n");
            continue;
        }
        text[n < 32 ? n : 32] = 0;
        number(r.rssi);
        hal_uart_puts(BOARD_SERIAL, " dBm ");
        hal_uart_puts(BOARD_SERIAL, text);
        hal_uart_puts(BOARD_SERIAL, "\n");
        char answer[] = "got ?";
        answer[4] = (char)('0' + n % 10);
        if (sx1278_send(&r, answer, 5) != HAL_OK || sx1278_listen(&r) != HAL_OK)
            hal_uart_puts(BOARD_SERIAL, "ERR answer\n");
    }
}
