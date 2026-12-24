/* Works for hours and says every ten seconds how it is: clocks across their wrap, a beat of 1 kHz, the flash
 * through the cache, the settings in the flash, the port to the computer. */
#include "board.h"
#include "hal.h"
#include "hal_store.h"
#include "hal_timer.h"
#include "hal_usb.h"

#define FLASH ((const volatile uint32_t *)0x3c000000u)
#define WORDS (1024u * 1024u / 4u)

static volatile uint32_t beats;

static void beat(void *context) {
    (void)context;
    beats++;
}

static void text(const char *s) {
    hal_usb_puts(BOARD_HOST, s);
}

static void number(const char *name, uint32_t value) {
    char digits[11];
    int at = sizeof digits - 1;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    text(name);
    text(digits + at);
}

/* The first megabyte, read anew: the cache holds 16 KB of it. */
static uint32_t sum(void) {
    uint32_t all = 0;
    for (uint32_t i = 0; i < WORDS; i++) {
        all = (all << 1 | all >> 31) ^ FLASH[i];
        if (i % 65536 == 0)
            hal_watchdog_feed();
    }
    return all;
}

struct kept {
    uint32_t count, check;
};

int main(void) {
    uint32_t resets = (uint32_t)hal_reset_reason();
    hal_usb_init(BOARD_HOST);
    hal_every(1000, beat, NULL);
    hal_watchdog_start(5000);
    struct kept k = {0, 0};
    int found = hal_store_read(&k, sizeof k);
    if (found || k.check != ~k.count)
        k.count = 0;
    uint32_t first = sum(), bad_sums = 0, bad_stores = 0, slow = 0, heard = 0, lines = 0;
    /* `beats` and the milliseconds come from one timer, so nothing may lie between them for ever. */
    uint32_t next = hal_millis(), began = beats - next;
    bool greeted = false;
    for (;;) {
        hal_watchdog_feed();
        for (int c; (c = hal_usb_get(BOARD_HOST)) >= 0;) {
            char back = (char)c;
            hal_usb_write(BOARD_HOST, &back, 1);
            heard++;
        }
        if (!greeted && hal_usb_connected(BOARD_HOST) && hal_millis() > 1500) {
            greeted = true;
            number("boot reason=", resets);
            number(" stored=", k.count);
            number(" sum=", first);
            text("\r\n");
        }
        uint32_t now = hal_millis();
        if ((int32_t)(now - next) < 0) {
            uint32_t from = hal_micros();
            hal_sleep_ms(1);
            if (hal_micros() - from > 2500)
                slow++;
            continue;
        }
        next += 10000;
        lines++;
        if (sum() != first)
            bad_sums++;
        /* Every five minutes: flash bears some ten thousand writes. */
        if (lines % 30 == 0) {
            struct kept n = {k.count + 1, ~(k.count + 1)}, back = {0, 0};
            if (hal_store_write(&n, sizeof n) || hal_store_read(&back, sizeof back) || back.count != n.count ||
                back.check != n.check)
                bad_stores++;
            else
                k = n;
        }
        uint32_t ms = hal_millis(), us = hal_micros();
        number("t=", ms);
        number(" us=", us);
        number(" beats=", beats);
        number(" lag=", ms + began - beats);
        number(" sums=", bad_sums);
        number(" stores=", bad_stores);
        number(" stored=", k.count);
        number(" slow=", slow);
        number(" heard=", heard);
        text("\r\n");
    }
}
