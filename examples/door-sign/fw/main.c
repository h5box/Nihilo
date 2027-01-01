/* A sign for the door of a meeting room. It sleeps until the time that the server has named, a button or a cable wakes
 * it, fetches its page, shows it if it is another one, and sleeps again. */
#include "board.h"
#include "epaper42.h"
#include "fetch.h"
#include "hal_sleep.h"
#include "page.h"
#include "settings.h"
#include "words.h"

enum {
    WATCHDOG_MS = 30000, /* the longest wait inside is the 20 s in which a network may let it in */
    NAP_MS = 20000,
    RETRY_S = 300,
    RETRY_LONGEST_S = 6 * 3600, /* an attempt that fails costs up to 0.5 mAh */
    DAY_MS = 24 * 3600 * 1000,  /* the maker of the glass wants a new picture within that time */
    EMPTY_MV = 3450,            /* below that the regulator of the radio has no 3.3 V left when it sends */
    FILLED_MV = 3600,
    SETTLE_MS = 300, /* 0.5 Mohm and 100 nF at the cell's divider, six times over */
};

static const epaper42 paper = {.bus = BOARD_PAPER,
                               .cs = BOARD_PAPER_CS,
                               .dc = BOARD_PAPER_DC,
                               .reset = BOARD_PAPER_RESET,
                               .busy = BOARD_PAPER_BUSY};

static const page UNSET = {
    .room = "New sign",
    .title = "Hello",
    .below = "Plug a USB cable into a computer,",
    .next = "open its serial port, 115200 baud, type: help",
};
static const page WAITS = {.room = "Meeting room", .title = "No page yet"};

static settings known;
static page now;    /* as the server has sent it */
static view wanted; /* and as it is to be shown */
static struct shown {
    page page;
    char trouble[64];
    bool charging;
    uint32_t at;
} shown;
static bool plugged, empty;

static uint32_t cell_mv(void) {
    return (uint32_t)((uint64_t)hal_adc_read(BOARD_CELL) * hal_supply_mv() * 2 / 65535);
}

/* A lithium cell at rest, as its maker draws it. */
static int8_t percent(uint32_t mv) {
    static const uint16_t AT[] = {3000, 3550, 3680, 3820, 3980, 4200};
    if (mv <= AT[0])
        return 0;
    for (int i = 1; i < 6; i++)
        if (mv < AT[i])
            return (int8_t)(20 * (i - 1) + (int)(20 * (mv - AT[i - 1]) / (uint32_t)(AT[i] - AT[i - 1])));
    return 100;
}

static void plug(bool in) {
    plugged = in;
    if (in) {
        hal_uart_init(BOARD_USB, 115200);
        settings_restart();
    } else {
        /* The bridge lives on the cable alone: a line that rests high would feed it. */
        hal_pin_mode(BOARD_USB.tx.pin, HAL_IN_PULLDOWN);
        hal_pin_mode(BOARD_USB.rx.pin, HAL_IN_PULLDOWN);
    }
}

/* What somebody wants: "left" or "right" for a button, "cable", "" for a page at once; NULL: nothing. */
static const char *asked;

/* Looks at the buttons, the cable and what is typed there. */
static void look(void) {
    static bool was_left, was_right;
    hal_watchdog_feed();
    bool left = !hal_pin_read(BOARD_TAKE), right = !hal_pin_read(BOARD_FREE);
    if ((left && !was_left) || (right && !was_right)) {
        hal_sleep_ms(10); /* contacts bounce */
        left = left && !hal_pin_read(BOARD_TAKE);
        right = right && !hal_pin_read(BOARD_FREE);
        if ((left && !was_left) || (right && !was_right)) {
            asked = left && !was_left ? "left" : "right";
            hal_pin_write(BOARD_FELT, true);
        }
    }
    was_left = left;
    was_right = right;
    if (hal_pin_read(BOARD_PLUG) != plugged) {
        hal_sleep_ms(50);
        if (hal_pin_read(BOARD_PLUG) != plugged) {
            plug(!plugged);
            asked = asked ? asked : "cable";
        }
    }
    if (plugged && settings_listen(&known) == HEARD_NOW)
        asked = "";
}

static void draw(bool always) {
    const char *trouble = wanted.trouble ? wanted.trouble : "";
    wanted.charging = plugged;
    bool same = words_same(shown.trouble, trouble) && shown.charging == plugged &&
                !memcmp(&shown.page, wanted.page, sizeof shown.page);
    if (same && !always && hal_millis() - shown.at < DAY_MS)
        return;
    wanted.percent = percent(cell_mv());
    hal_watchdog_feed();
    int bad = epaper42_show(&paper, page_row, &wanted);
    hal_pin_write(BOARD_FELT, false);
    for (uint32_t since = hal_millis(); epaper42_busy(&paper) && hal_millis() - since < 15000; hal_sleep_ms(2))
        look();
    hal_watchdog_feed();
    if (!bad)
        bad = epaper42_finish(&paper);
    hal_watchdog_feed();
    if (bad && plugged)
        settings_say("The glass does not answer", "");
    shown.page = *wanted.page;
    words_copy(shown.trouble, sizeof shown.trouble, trouble);
    shown.charging = wanted.charging;
    shown.at = hal_millis();
}

/* Until somebody wants something, or the time is over. */
static const char *rest(uint32_t ms) {
    const uint32_t since = hal_millis();
    for (;;) {
        look();
        uint32_t gone = hal_millis() - since;
        if (asked || gone >= ms) {
            const char *what = asked ? asked : "";
            asked = NULL;
            return what;
        }
        /* On a cable it has to hear what is typed. */
        if (plugged)
            hal_sleep_ms(2);
        else
            hal_sleep_deep(ms - gone < NAP_MS ? ms - gone : NAP_MS);
    }
}

int main(void) {
    hal_init();
    epaper42_init(&paper);
    fetch_init();
    hal_pin_mode(BOARD_FELT, HAL_OUT);
    hal_pin_mode(BOARD_TAKE, HAL_IN_PULLUP);
    hal_pin_mode(BOARD_FREE, HAL_IN_PULLUP);
    hal_pin_mode(BOARD_PLUG, HAL_IN);
    hal_pin_wakes(BOARD_TAKE, true);
    hal_pin_wakes(BOARD_FREE, true);
    hal_pin_wakes(BOARD_PLUG, true);
    hal_watchdog_start(WATCHDOG_MS);
    settings_load(&known);
    now = WAITS;
    hal_sleep_ms(SETTLE_MS);
    plug(hal_pin_read(BOARD_PLUG));

    const char *why = "";
    uint32_t due = hal_millis(), retry_s = RETRY_S;
    bool first = true;
    static char trouble[64];
    for (;;) {
        const uint32_t cell = cell_mv(), begun = hal_millis();
        const bool cable = words_same(why, "cable"), was_empty = empty;
        empty = !plugged && cell < (empty ? FILLED_MV : EMPTY_MV);
        wanted.page = &now;
        if (!settings_complete(&known)) {
            wanted.page = &UNSET;
            wanted.trouble = NULL;
            due = begun + DAY_MS;
        } else if (empty) {
            wanted.trouble = "Not up to date: the battery is empty";
            due = begun + RETRY_LONGEST_S * 1000;
        } else if (!cable || was_empty) {
            const char *button = why[0] == 'l' && now.left[0] ? why : why[0] == 'r' && now.right[0] ? why : "";
            uint32_t wait_s;
            const char *bad = fetch(&known, button, cell, &now, &wait_s);
            if (plugged)
                settings_say(bad ? "No page: " : "Got the page", bad ? bad : "");
            if (!bad) {
                wanted.trouble = NULL;
                retry_s = RETRY_S;
            } else {
                /* One failure by itself is not worth 3 s of flicker, unless somebody stands there. */
                if (first || why[0] || plugged || retry_s > RETRY_S) {
                    words_add(words_add(trouble, "Not up to date: "), bad);
                    wanted.trouble = trouble;
                }
                wait_s = retry_s;
                retry_s = retry_s * 2 > RETRY_LONGEST_S ? RETRY_LONGEST_S : retry_s * 2;
            }
            due = begun + wait_s * 1000;
        }
        draw(first);
        first = false;
        hal_pin_write(BOARD_FELT, asked && asked[0] != 'c');
        int32_t left = (int32_t)(due - hal_millis());
        why = rest(left > 0 ? (uint32_t)left : 0);
    }
}
