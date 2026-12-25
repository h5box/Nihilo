/* Says hello to the computer, counts, and sends back what it hears. */
#include "board.h"
#include "hal.h"
#include "hal_sleep.h"
#include "hal_timer.h"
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

static volatile uint32_t beats, changes, unwatched;
static volatile bool slow;

static void on_change(void) {
    changes++;
}

static void tick(void *context) {
    uint32_t before = changes;
    beats++;
    hal_pin_write(*(const hal_pin *)context, beats & 1);
    if (slow)
        hal_delay_us(350);
    slow = false;
    /* The watcher of the pin comes while this still runs, within 100 instructions. */
    for (uint32_t since = hal_cycles(); changes == before && hal_cycles() - since < 400;) {
    }
    if (changes == before)
        unwatched++;
}

/* Between two beats: 9900 us hold 99 more of them. */
static void count_beats(void) {
    uint32_t first = beats;
    while (beats == first) {
    }
    first = beats;
    uint32_t from = hal_micros();
    slow = true;
    while (hal_micros() - from < 9950) {
    }
    uint32_t counted = beats - first;
    number(counted);
    hal_usb_puts(BOARD_HOST, " beats in 9950 us, ");
    hal_usb_puts(BOARD_HOST, unwatched ? "not all watched\r\n" : "all watched\r\n");
    if (hal_every(3000000, tick, NULL) == HAL_ERANGE)
        hal_usb_puts(BOARD_HOST, "no 3 MHz\r\n");
}

/* A quarter of a second in the cache, then one in which each load brings a new line of 32 bytes: 16 KiB of cache
 * against 512 KiB. As in examples/truth/stairs, which a real chip has run with a meter in its cable. */
static void work(void) {
    for (uint32_t began = hal_micros(); hal_micros() - began < 250000;)
        for (int i = 0; i < 200; i++)
            __asm__ volatile(".rept 64\n nop\n .endr");
    uint32_t at = 0;
    for (uint32_t began = hal_micros(); hal_micros() - began < 250000;)
        for (int i = 0; i < 100; i++) {
            (void)*(const volatile uint32_t *)(0x3c000000u + at);
            at = (at + 32) & 0x7ffff;
        }
}

int main(void) {
    static const hal_pin beat = BOARD_BEAT;
    hal_pin_mode(beat, HAL_OUT);
    hal_pin_watch(beat, HAL_EDGE_BOTH, on_change);
    hal_every(10000, tick, (void *)&beat);
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_usb_init(BOARD_HOST);
    bool greeted = false, lost = false, watched = false, sleepy = false;
    for (uint32_t ticks = 0, next = hal_millis();;) {
        if (sleepy)
            hal_sleep_deep(50);
        else
            hal_idle();
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += 100;
            ticks++;
            hal_pin_write(BOARD_LAMP, ticks & 1);
            if (!hal_usb_connected(BOARD_HOST)) {
                /* A wire was shorted. */
                if (hal_usb_given_up(BOARD_HOST))
                    hal_usb_replug(BOARD_HOST);
            } else {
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
        if (watched)
            hal_watchdog_feed();
        /* Together, for the computer may fetch only a few packets a millisecond. */
        uint8_t heard[64];
        size_t count = 0;
        for (int c; count < sizeof heard && (c = hal_usb_get(BOARD_HOST)) >= 0;) {
            if (c == '#') {
                much();
            } else if (c == '*') {
                count_beats();
            } else if (c == '~') {
                work();
            } else if (c == '_') {
                hal_every(0, NULL, NULL);
                sleepy = true;
            } else if (c == '%') {
                hal_watchdog_start(500);
                watched = true;
            } else if (c == '!') {
                hal_watchdog_start(100);
                for (;;) {
                }
            } else {
                heard[count++] = (uint8_t)c;
            }
        }
        if (count)
            hal_usb_write(BOARD_HOST, heard, count);
    }
}
