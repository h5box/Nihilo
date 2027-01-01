/* An STM32F103 that joins `nihilo dev`: it says its supply, and its light shines for as long as somebody holds the
 * button of the page. It writes no flash and drives no pin but that of the light and that of the serial port. */
#include "board.h"
#include "hal.h"
#include "live.h"

enum {
    BAUD = 115200,
    AT_ONCE = 2, /* bytes that the serial port takes without waiting */
    EVERY_MS = 50,
};

static const live_channel SAYS[] = {{"volts V3V3", "V", 1000}, {"lit", "", 1}, {"orders", "", 1}, {"lost", "", 1}};
enum { CHANNELS = sizeof SAYS / sizeof *SAYS };

static uint8_t room[512];
static live on_cable;

static void put(void *to, const uint8_t *bytes, size_t n) {
    (void)to;
    hal_uart_write(BOARD_SERIAL, bytes, n);
}

int main(void) {
    hal_pin_write(BOARD_LIGHT, true); /* dark: it hangs on the supply */
    hal_pin_mode(BOARD_LIGHT, HAL_OUT);
    hal_uart_init(BOARD_SERIAL, BAUD);
    if (!live_begin(&on_cable, &(live_setup){.says = SAYS,
                                             .channels = CHANNELS,
                                             .text = true,
                                             .room = room,
                                             .bytes = sizeof room,
                                             .baud = BAUD,
                                             .at_once = AT_ONCE,
                                             .put = put}))
        return 1;
    bool lit = false;
    int32_t orders = 0;
    for (uint32_t next = hal_millis();;) {
        for (int c; (c = hal_uart_get(BOARD_SERIAL)) >= 0;)
            live_byte(&on_cable, (uint8_t)c);
        for (int c; (c = live_get(&on_cable)) >= 0;) {
            if (c == '0' || c == '1') {
                lit = c == '1';
                orders++;
            } else if (c == '?') {
                live_text(&on_cable, "1: light, 0: dark\n", 18);
            }
        }
        /* Nobody holds the button any more. */
        if (!live_ordered(&on_cable))
            lit = false;
        hal_pin_write(BOARD_LIGHT, !lit);
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += EVERY_MS;
            live_row(&on_cable, (int32_t[]){(int32_t)hal_supply_mv(), lit, orders, (int32_t)live_lost(&on_cable)});
        }
        live_beat(&on_cable);
    }
}
