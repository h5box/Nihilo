/* Tells a broker every ten seconds how warm and how humid the room is. */
#include "board.h"
#include "esp_at_drv.h"
#include "sht40_drv.h"

#define TOPIC "room/climate"
#define EVERY 10000 /* ms */

static esp_at radio;

static int go_online(void) {
    static const esp_at_broker home = {.host = "192.168.3.102",
                                       .port = 1883,
                                       .id = "room-climate",
                                       .user = "espressif",
                                       .password = "123456789",
                                       .will_topic = TOPIC,
                                       .will = "offline",
                                       .alive_s = 20};
    int e = radio.joined ? 0 : esp_at_start(&radio, BOARD_RADIO);
    if (!e && !radio.joined)
        e = esp_at_join(&radio, "espressif", "1234567890");
    return e ? e : esp_at_mqtt_connect(&radio, &home);
}

/* 2150 becomes 21.50. */
static char *hundredths(char *at, int32_t value) {
    char digits[8];
    int n = 0;
    uint32_t left = value < 0 ? -(uint32_t)value : (uint32_t)value;
    if (value < 0)
        *at++ = '-';
    do {
        digits[n++] = (char)('0' + left % 10);
        left /= 10;
    } while (left || n < 3);
    while (n) {
        *at++ = digits[--n];
        if (n == 2)
            *at++ = '.';
    }
    return at;
}

/* The device is for nothing else, so it goes on with nothing else before the sensor answers. */
static void measure(sht40_sample *air) {
    bool lit = true;
    while (sht40_read(BOARD_BUS, BOARD_ENV_ADDRESS, air)) {
        lit = !lit;
        hal_pin_write(BOARD_LIGHT, lit);
        hal_sleep_ms(125);
    }
}

static int report(void) {
    sht40_sample air;
    char text[32], *at;
    measure(&air);
    at = hundredths(text, air.centi_celsius);
    *at++ = ' ', *at++ = 'C', *at++ = ' ';
    at = hundredths(at, air.centi_percent);
    *at++ = ' ', *at++ = '%';
    return esp_at_mqtt_publish(&radio, TOPIC, text, (size_t)(at - text), true);
}

int main(void) {
    hal_init();
    hal_uart_init(BOARD_RADIO, 115200);
    hal_i2c_init(BOARD_BUS, BOARD_BUS_HERTZ);
    hal_pin_write(BOARD_LIGHT, true);
    hal_pin_mode(BOARD_LIGHT, HAL_OUT);
    sht40_sample first;
    measure(&first);
    hal_pin_write(BOARD_LIGHT, true);
    uint32_t last = hal_millis() - EVERY;
    for (;;) {
        esp_at_poll(&radio);
        if (!radio.online)
            hal_pin_write(BOARD_LIGHT, true);
        if (!radio.online && go_online()) {
            hal_sleep_ms(1000);
        } else if (hal_millis() - last >= EVERY) {
            last = hal_millis();
            hal_pin_write(BOARD_LIGHT, report() != 0);
        }
    }
}
