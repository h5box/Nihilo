#include "board.h"
#include "hal.h"
#include "lin_drv.h"

#define TEXT 0x10

static const lin_bus bus = {.port = BOARD_LIN, .baud = 19200};

static void say(const char *text) {
    size_t n = 0;
    while (text[n] && n < 8)
        n++;
    (void)lin_send(&bus, TEXT, (const uint8_t *)text, n);
}

static void ask(uint32_t patience_ms) {
    uint8_t answer;
    int e = lin_ask(&bus, TEXT, &answer, 1, patience_ms);
    if (!e) {
        char text[] = "got ?";
        text[4] = (char)answer;
        say(text);
    } else {
        say(e == HAL_ETIMEOUT ? "nobody" : e == HAL_EDATA ? "wrong" : "bus");
    }
}

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_AWAKE, HAL_OUT);
    lin_start(&bus);
    hal_pin_write(BOARD_AWAKE, true);
    hal_sleep_ms(10);
    if (!lin_send(&bus, TEXT, (const uint8_t *)"hello", 5))
        say("sent");
    ask(30);
    ask(80);
    ask(80);
    hal_pin_write(BOARD_AWAKE, false);
    while (hal_millis() < 300)
        hal_sleep_ms(1);
    hal_pin_write(BOARD_AWAKE, true);
    hal_sleep_ms(1);
    say("back");
    for (;;)
        hal_sleep_ms(1000);
}
