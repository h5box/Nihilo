/* Does with the driver what the terminal says with one letter, prints what became of it, and shows what others publish.
 */
#include "board.h"
#include "esp_at_drv.h"

static esp_at radio;

static void print(const char *text) {
    hal_uart_puts(BOARD_SERIAL, text);
}

static void number(int n) {
    char text[8];
    int at = sizeof text;
    unsigned left = n < 0 ? (unsigned)-n : (unsigned)n;
    text[--at] = 0;
    do
        text[--at] = (char)('0' + left % 10);
    while (left /= 10);
    if (n < 0)
        text[--at] = '-';
    print(text + at);
}

static void result(const char *what, int code) {
    print(what);
    print("=");
    number(code);
    print("\n");
}

static void heard(const char *topic, const char *text, size_t n) {
    print("<");
    print(topic);
    print("|");
    print(text);
    print("|");
    number((int)n);
    print(">\n");
}

static int connect(const char *password) {
    const esp_at_broker home = {.host = "192.168.3.102",
                                .port = 8883,
                                .id = "room-3",
                                .user = "espressif",
                                .password = password,
                                .will_topic = "room/3/state",
                                .will = "gone",
                                .alive_s = 10};
    return esp_at_mqtt_connect(&radio, &home);
}

static void act(int letter) {
    static const char state[] = "on, \"warm\" \\ 21";
    static char inbox[64];
    switch (letter) {
    case 's':
        result("start", esp_at_start(&radio, BOARD_RADIO));
        esp_at_mqtt_hear(&radio, heard, inbox, sizeof inbox);
        break;
    case 'j':
        result("join", esp_at_join(&radio, "espressif", "1234567890"));
        break;
    case 'c':
        result("connect", connect("123456789"));
        break;
    case 'w':
        result("wrong", connect("guessed"));
        break;
    case 'u':
        result("subscribe", esp_at_mqtt_subscribe(&radio, "room/3/#"));
        break;
    case 'p':
        result("publish", esp_at_mqtt_publish(&radio, "room/3/state", state, sizeof state - 1, true));
        break;
    case 'x':
        result("close", esp_at_mqtt_close(&radio));
        break;
    default:
        break;
    }
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_SERIAL, 115200);
    hal_uart_init(BOARD_RADIO, 115200);
    bool online = false;
    uint16_t lost = 0;
    radio.port = BOARD_RADIO;
    for (;;) {
        int letter = hal_uart_get(BOARD_SERIAL);
        if (letter >= 0)
            act(letter);
        esp_at_poll(&radio);
        if (radio.online != online)
            print((online = radio.online) ? "online\n" : "offline\n");
        if (radio.lost != lost)
            result("lost", lost = radio.lost);
    }
}
