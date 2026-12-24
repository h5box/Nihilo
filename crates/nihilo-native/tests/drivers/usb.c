#include "say.h"

#include "hal_usb.h"

static void much(void) {
    static char block[4096];
    for (size_t i = 0; i < sizeof block; i++) {
        block[i] = (char)('0' + i % 10);
    }
    if (hal_usb_write(BOARD_HOST, block, sizeof block)) {
        say("lost\n");
    } else {
        hal_usb_puts(BOARD_HOST, "\nend of 4096 bytes\n");
    }
}

static void sleeps(void) {
    int32_t n = 0, sum = 0;
    hal_sleep_ms(50);
    for (int c = 0; c != '\n';) {
        if ((c = hal_usb_get(BOARD_HOST)) >= 0) {
            n++;
            sum += c;
        }
    }
    say("slept");
    say_number(n);
    say(" sum");
    say_number(sum);
    say("\n");
}

int main(void) {
    say_begin();
    hal_usb_init(BOARD_HOST);
    say("init\n");
    uint32_t start = hal_millis();
    int first = hal_usb_puts(BOARD_HOST, "nobody hears this"), second = hal_usb_puts(BOARD_HOST, "nor this");
    /* The first one may lie in a buffer of the chip, where nobody will fetch it. */
    say(first == HAL_OK || first == HAL_ETIMEOUT ? "time-out" : "wrong");
    say_number(second);
    uint32_t took = hal_millis() - start;
    say(" in");
    say_number(took >= 20 && took <= 22 ? 20 : (int32_t)took);
    say(" ms\n");
    for (bool was = false;; hal_idle()) {
        bool is = hal_usb_connected(BOARD_HOST);
        if (is != was) {
            say(is ? "there\n" : "gone\n");
            if (is) {
                hal_usb_puts(BOARD_HOST, "hello\n");
            }
        }
        was = is;
        if (hal_usb_given_up(BOARD_HOST)) {
            say("given up\n");
            hal_usb_replug(BOARD_HOST);
        }
        for (int c; (c = hal_usb_get(BOARD_HOST)) >= 0;) {
            uint8_t byte = (uint8_t)c;
            if (byte == '#') {
                hal_usb_puts(BOARD_HOST, "[0123456789012345678901234567890123456789012345678901234567890]\n");
            } else if (byte == '*') {
                much();
            } else if (byte == '%') {
                hal_usb_replug(BOARD_HOST);
            } else if (byte == '!') {
                sleeps();
            } else {
                hal_usb_write(BOARD_HOST, &byte, 1);
            }
        }
    }
}
