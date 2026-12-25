/* A box that is put into the flash and read from there after a watchdog has bitten. The words come over USB, each with
 * a line end. */
#include "black_box.h"
#include "board.h"
#include "hal.h"
#include "hal_store.h"
#include "hal_usb.h"

enum { LEVEL, PULLED, PC, CHANNELS };
static const box_channel SEEN[CHANNELS] = {
    [LEVEL] = {"level", "", BOX_STATE, 1, 0},
    [PULLED] = {"pulled", "", BOX_STATE, 1, 0},
    [PC] = {"pc", "", BOX_COMMAND, 1, 0},
};
BOX_ROOM(room, BOX_WORDS(CHANNELS, 100));
static black_box box;
static uint32_t kept[BOX_WORDS(CHANNELS, 40)];

static void put(void *to, const char *text, size_t n) {
    (void)to;
    hal_usb_write(BOARD_HOST, text, n);
}

static bool is(const char *a, const char *b) {
    while (*a && *a == *b)
        a++, b++;
    return *a == *b;
}

static void save(void) {
    black_box copy;
    uint32_t from = hal_micros();
    int e = box_copy(&box, &copy, kept, sizeof kept) ? hal_store_write(kept, sizeof kept) : HAL_EDATA;
    uint32_t ms = (hal_micros() - from) / 1000;
    char text[] = "saved 0 in 0000 ms\r\n";
    text[6] = (char)('0' - e);
    for (int i = 14; i > 10; i--, ms /= 10)
        text[i] = (char)('0' + ms % 10);
    hal_usb_puts(BOARD_HOST, text);
}

static void old(void) {
    black_box last;
    if (hal_store_read(kept, sizeof kept) == HAL_OK && box_open(&last, kept, sizeof kept, SEEN, CHANNELS))
        box_print(&last, BOARD_NAME, "old", put, 0);
    else
        hal_usb_puts(BOARD_HOST, "nothing is stored\r\n");
}

int main(void) {
    hal_usb_init(BOARD_HOST);
    hal_pin_mode(BOARD_PROBE, HAL_IN_PULLDOWN);
    box_begin(&box, room, sizeof room, SEEN, CHANNELS, hal_reset_reason());
    hal_watchdog_start(1000);

    bool pulled = false;
    char word[16];
    size_t length = 0;
    for (uint32_t next = hal_millis();;) {
        hal_watchdog_feed();
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += 20;
            box_note(&box, LEVEL, hal_pin_read(BOARD_PROBE));
        }
        box_note(&box, PULLED, pulled);
        int c = hal_usb_get(BOARD_HOST);
        if (c < 0) {
            hal_idle();
            continue;
        }
        if (c != '\n') {
            if (c != '\r' && length < sizeof word - 1)
                word[length++] = (char)c;
            continue;
        }
        word[length] = 0;
        box_text(&box, PC, word, length);
        length = 0;
        if (is(word, "pull")) {
            pulled = !pulled;
            hal_pin_mode(BOARD_PROBE, pulled ? HAL_IN_PULLUP : HAL_IN_PULLDOWN);
        } else if (is(word, "hang")) {
            for (;;)
                __asm__ volatile("");
        } else if (is(word, "save")) {
            save();
        } else if (is(word, "old")) {
            old();
        }
    }
}
