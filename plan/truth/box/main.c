/* What a bare chip can see of itself: a pin that its own resistors pull up or down, and how long a
 * piece of work takes. The words come over USB, each with a line end. */
#include "black_box.h"
#include "board.h"
#include "hal.h"
#include "hal_usb.h"

enum { LEVEL, WORK, PULLED, STARTS, PC };
static const box_channel SEEN[] = {
    [LEVEL] = {"level", "", BOX_STATE, 1, 0},   [WORK] = {"work", "s", BOX_MEASURED, 1000000, 40},
    [PULLED] = {"pulled", "", BOX_STATE, 1, 0}, [STARTS] = {"starts", "", BOX_STATE, 1, 0},
    [PC] = {"pc", "", BOX_COMMAND, 1, 0},
};
BOX_ROOM(room, BOX_WORDS(5, 500));
static black_box box;

/* Told apart from chance by its complement. */
static uint32_t starts[2] __attribute__((section(".noinit")));

static void put(void *to, const char *text, size_t n) {
    (void)to;
    hal_usb_write(BOARD_HOST, text, n);
}

static bool is(const char *a, const char *b) {
    while (*a && *a == *b)
        a++, b++;
    return *a == *b;
}

static int32_t work_us(void) {
    static volatile uint32_t result;
    uint32_t from = hal_micros(), x = from | 1;
    for (int i = 0; i < 20000; i++)
        x = x * 1664525u + 1013904223u;
    result = x;
    return (int32_t)(hal_micros() - from);
}

int main(void) {
    hal_usb_init(BOARD_HOST);
    hal_pin_mode(BOARD_PROBE, HAL_IN_PULLDOWN);
    box_begin(&box, room, sizeof room, SEEN, 5, hal_reset_reason());
    starts[0] = starts[0] == ~starts[1] ? starts[0] + 1 : 1;
    starts[1] = ~starts[0];
    box_note(&box, STARTS, (int32_t)starts[0]);
    hal_watchdog_start(1000);

    bool pulled = false;
    char word[16];
    size_t length = 0;
    for (uint32_t next = hal_millis();;) {
        hal_watchdog_feed();
        if ((int32_t)(hal_millis() - next) >= 0) {
            next += 20;
            box_note(&box, LEVEL, hal_pin_read(BOARD_PROBE));
            box_note(&box, WORK, work_us());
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
        } else if (is(word, "box")) {
            box_print(&box, BOARD_NAME, "box", put, 0);
        }
    }
}
