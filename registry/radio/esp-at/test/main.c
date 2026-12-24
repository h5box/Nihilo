/* Does with the driver what the terminal says with one letter, prints what became of it, and passes on what the
 * server says. */
#include "board.h"
#include "esp_at_drv.h"

/* All that has to be escaped in a command. */
#define NAME "Bolts, \"nuts\" \\ more"
#define PASSWORD "a,b\"c\\d"

static esp_at radio;

static void result(const char *what, int code) {
    char text[8];
    int at = sizeof text;
    unsigned left = code < 0 ? (unsigned)-code : (unsigned)code;
    text[--at] = 0;
    text[--at] = '\n';
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (code < 0)
        text[--at] = '-';
    hal_uart_puts(BOARD_SERIAL, what);
    hal_uart_puts(BOARD_SERIAL, "=");
    hal_uart_puts(BOARD_SERIAL, text + at);
}

/* 0123456789 again and again: a byte that is missing or comes twice shows. */
static void send_much(int count) {
    static uint8_t much[600];
    for (int i = 0; i < count; i++)
        much[i] = (uint8_t)('0' + i % 10);
    result("much", esp_at_send(&radio, much, (size_t)count));
}

static uint32_t counted;
static bool broken;

/* Counts what is digits in this order, and shows the rest. */
static void show(const char *from, int count) {
    for (int i = 0; i < count; i++) {
        if (from[i] >= '0' && from[i] <= '9') {
            broken |= from[i] != (char)('0' + counted % 10);
            counted++;
        } else if (from[i] == '!') {
            result(broken ? "broken" : "counted", (int)counted);
        } else {
            hal_uart_write(BOARD_SERIAL, from + i, 1);
        }
    }
}

static void act(int letter) {
    switch (letter) {
    case 's':
        result("start", esp_at_start(&radio, BOARD_RADIO));
        break;
    case 'j':
        result("join", esp_at_join(&radio, NAME, PASSWORD));
        break;
    case 'w':
        result("wrong", esp_at_join(&radio, NAME, "guessed"));
        break;
    case 'n':
        result("nobody", esp_at_join(&radio, "elsewhere", PASSWORD));
        break;
    case 'o':
        result("open", esp_at_open(&radio, "server.example", 8080));
        break;
    case 'p':
        result("port", esp_at_open(&radio, "192.168.3.102", 81));
        break;
    case 'h':
        result("host", esp_at_open(&radio, "nowhere.example", 8080));
        break;
    case 'a':
        result("away", esp_at_open(&radio, "192.168.3.77", 8080));
        break;
    case 'm':
        send_much(600);
        break;
    case 'c':
        result("close", esp_at_close(&radio));
        break;
    /* As if the controller had been reset in the middle of sending. */
    case 'x':
        hal_uart_puts(BOARD_RADIO, "AT+CIPSEND=256\r\nabc");
        break;
    case 'z':
        hal_sleep_ms(1000);
        break;
    default:
        break;
    }
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_init(BOARD_RADIO, 115200);
    radio.port = BOARD_RADIO;
    bool joined = false, open = false;
    for (;;) {
        int letter = hal_uart_get(BOARD_SERIAL);
        if (letter >= 0)
            act(letter);
        char text[64];
        int count = radio.open || radio.waits ? esp_at_receive(&radio, text, sizeof text) : 0;
        if (count > 0)
            show(text, count);
        else if (count < 0 && count != ESP_AT_ECLOSED)
            result("receive", count);
        esp_at_poll(&radio);
        if (radio.joined != joined)
            hal_uart_puts(BOARD_SERIAL, (joined = radio.joined) ? "in\n" : "out\n");
        if (radio.open != open)
            hal_uart_puts(BOARD_SERIAL, (open = radio.open) ? "connected\n" : "alone\n");
    }
}
