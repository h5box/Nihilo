/* A lamp that a server switches: it says 1 or 0. */
#include "board.h"
#include "esp_at_drv.h"

static esp_at radio;

static void go_online(void) {
    while (!radio.open) {
        if (!radio.joined && esp_at_start(&radio, BOARD_RADIO) == 0)
            esp_at_join(&radio, "espressif", "1234567890");
        if (!radio.joined || esp_at_open(&radio, "192.168.3.102", 8080))
            hal_sleep_ms(1000);
    }
    esp_at_send(&radio, "lamp\n", 5);
}

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_uart_init(BOARD_RADIO, 115200);
    for (;;) {
        char c;
        int n = esp_at_receive(&radio, &c, 1);
        if (n < 0)
            go_online();
        if (n == 1)
            hal_pin_write(BOARD_LAMP, c == '1');
    }
}
