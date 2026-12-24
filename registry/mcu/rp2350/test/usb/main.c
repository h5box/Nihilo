/* Says hello to the computer, counts, and sends back what it hears. */
#include "board.h"
#include "hal.h"
#include "hal_usb.h"

static void number(uint32_t value) {
    char text[11];
    int at = sizeof text - 1;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    hal_usb_puts(BOARD_HOST, text + at);
}

static void much(void) {
    static char block[4096];
    for (size_t i = 0; i < sizeof block; i++)
        block[i] = (char)('0' + i % 10);
    hal_usb_puts(BOARD_HOST, "begin ");
    if (!hal_usb_write(BOARD_HOST, block, sizeof block))
        hal_usb_puts(BOARD_HOST, "\r\nend of 4096 bytes\r\n");
}

int main(void) {
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_usb_init(BOARD_HOST);
    bool greeted = false, lost = false;
    for (uint32_t ticks = 0, next = hal_millis();; hal_idle()) {
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += 100;
            ticks++;
            hal_pin_write(BOARD_LAMP, ticks & 1);
            if (hal_usb_connected(BOARD_HOST)) {
                if (!greeted) {
                    greeted = !hal_usb_puts(BOARD_HOST, "hello, reset ");
                    number(hal_reset_reason());
                    hal_usb_puts(BOARD_HOST, "\r\n");
                }
                if (lost)
                    hal_usb_puts(BOARD_HOST, "not fetched\r\n");
                lost = hal_usb_puts(BOARD_HOST, "tick ") != 0;
                number(ticks);
                hal_usb_puts(BOARD_HOST, "\r\n");
            }
        }
        for (int c; (c = hal_usb_get(BOARD_HOST)) >= 0;) {
            uint8_t byte = (uint8_t)c;
            if (byte == '#')
                much();
            else
                hal_usb_write(BOARD_HOST, &byte, 1);
        }
    }
}
