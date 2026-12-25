/* What a computer does with the port of the chip while it has the device disabled, while it sleeps and after it wakes
 * up. The program keeps in RAM when that changed, since nobody hears it meanwhile. Sent an 'l', it tells all: lines `ms
 * what value`, then `done`. Nothing is driven but the pins of the USB port, and the pull-up there never goes. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_usb.h"

enum { RESET, ASKED, FRAMES, GIVEN_UP, KINDS };
static const char *const NAMES[KINDS] = {"reset", "asked", "frames", "given_up"};

enum { ROOM = 400 };
static struct {
    uint32_t ms;
    uint8_t kind, value;
} kept[ROOM];
static uint32_t count;

static void keep(uint8_t kind, uint8_t value) {
    /* The first ones stay; how many there were is told. */
    if (count < ROOM) {
        kept[count].ms = hal_millis();
        kept[count].kind = kind;
        kept[count].value = value;
    }
    count++;
}

static void number(uint32_t value) {
    char text[12];
    int at = sizeof text - 1;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    hal_usb_puts(BOARD_HOST, text + at);
}

static void tell(void) {
    for (uint32_t i = 0; i < count && i < ROOM; i++) {
        number(kept[i].ms);
        hal_usb_puts(BOARD_HOST, " ");
        hal_usb_puts(BOARD_HOST, NAMES[kept[i].kind]);
        hal_usb_puts(BOARD_HOST, " ");
        number(kept[i].value);
        hal_usb_puts(BOARD_HOST, "\r\n");
    }
    hal_usb_puts(BOARD_HOST, "now ");
    number(hal_millis());
    hal_usb_puts(BOARD_HOST, "\r\nchanges ");
    number(count);
    hal_usb_puts(BOARD_HOST, "\r\ndone\r\n");
}

/* The driver takes the marks of the unit away, so they are looked at before each question to it. */
static void look(void) {
    static bool asked;
    uint32_t marks = USB_INT_RAW;
    if (marks & USB_BUS_RESET) {
        keep(RESET, 1);
        asked = false;
    } else if (!asked && (marks & USB_IN_ASKED)) {
        keep(ASKED, 1);
        asked = true;
    }
}

int main(void) {
    bool frames = false, given_up = false;
    hal_usb_init(BOARD_HOST);
    for (;;) {
        look();
        bool is = hal_usb_connected(BOARD_HOST);
        if (is != frames)
            keep(FRAMES, frames = is);
        look();
        is = hal_usb_given_up(BOARD_HOST);
        if (is != given_up)
            keep(GIVEN_UP, given_up = is);
        if (hal_usb_get(BOARD_HOST) == 'l')
            tell();
    }
}
