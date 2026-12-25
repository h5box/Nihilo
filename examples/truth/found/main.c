/* How a program can tell that a computer has found its port. The unit answers the computer by itself and says nothing
 * of it, but it has words that show the state of each endpoint. This program writes down how they change.
 *
 * `l` tells what was kept, lines `us what value`, then `done`. `c` forgets it. `r` pulls the plug by its pull-up and
 * puts it back, and keeps what follows. `m` does the same, but with the clock of the unit off for 40 s: a device that
 * never answers. Then only the levels of the two wires are kept, and at its end it comes back by itself. A computer
 * with a screen says there that it does not know the device.
 *
 * Nothing is driven but the pins of the USB port. */
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#include "hal_usb.h"

#define WORD(at) REG(0x60043000 + (at))
#define USB_CLOCK BIT(23) /* of SYSTEM_PERIP_CLK_EN0 */
#define INPUT_ENABLE BIT(9)
#define WIRES (3u << 18)
#define MUTE_US 40000000u

enum { MARKS, IN0, IN1, IN2, IN3, OUT0, OUT1, OUT2, WORDS, RESET = WORDS, STILL, MOVES, KINDS };
static const char *const NAMES[KINDS] = {"marks", "in0",  "in1",   "in2",   "in3",  "out0",
                                         "out1",  "out2", "reset", "still", "moves"};
static const uint8_t PLACE[WORDS] = {0x08, 0x28, 0x2c, 0x30, 0x34, 0x38, 0x3c, 0x40};

enum { ROOM = 3000 };
static struct {
    uint32_t us;
    uint16_t value;
    uint8_t kind;
} kept[ROOM];
static uint32_t count;
static uint16_t last[WORDS];

static void keep(uint8_t kind, uint32_t value) {
    if (count < ROOM) {
        kept[count].us = hal_micros();
        kept[count].kind = kind;
        kept[count].value = (uint16_t)value;
    }
    count++;
}

static void put(const char *text) {
    while (hal_usb_puts(BOARD_HOST, text) && hal_usb_connected(BOARD_HOST)) {
    }
}

static void number(uint32_t value, uint32_t base) {
    char text[12];
    int at = sizeof text - 1;
    text[at] = 0;
    do {
        text[--at] = "0123456789abcdef"[value % base];
        value /= base;
    } while (value);
    put(text + at);
}

static void tell(void) {
    for (uint32_t i = 0; i < count && i < ROOM; i++) {
        number(kept[i].us, 10);
        put(" ");
        put(NAMES[kept[i].kind]);
        put(" ");
        number(kept[i].value, kept[i].kind < WORDS ? 16 : 10);
        put("\r\n");
    }
    put("kept ");
    number(count, 10);
    put("\r\ndone\r\n");
}

/* The marks of a frame come each millisecond and say nothing here. */
static void look(void) {
    for (int i = 0; i < WORDS; i++) {
        uint16_t now = (uint16_t)(WORD(PLACE[i]) & (i == MARKS ? 0xfffu & ~USB_SOF : 0xffffu));
        if (now != last[i])
            keep((uint8_t)i, last[i] = now);
    }
    if (last[MARKS] & USB_BUS_RESET)
        USB_INT_CLR = 0xfff;
}

/* Both wires low for longer than the end of a packet is a reset, and nothing for 4 ms is a bus without frames. */
static void watch_wires(void) {
    uint32_t began = hal_micros(), since = began, level = GPIO_IN & WIRES;
    bool still = false, low = false;
    while (hal_micros() - began < MUTE_US) {
        uint32_t now = GPIO_IN & WIRES, at = hal_micros();
        if (now != level) {
            if (low)
                keep(RESET, (at - since) / 1000);
            else if (still)
                keep(MOVES, 1);
            level = now;
            since = at;
            still = low = false;
        } else if (!level && !low && at - since > 1000) {
            low = true;
        } else if (level && !still && at - since > 4000) {
            still = true;
            keep(STILL, level >> 18);
        }
    }
}

int main(void) {
    hal_init();
    hal_usb_init(BOARD_HOST);
    for (;;) {
        look();
        switch (hal_usb_get(BOARD_HOST)) {
        case 'l':
            tell();
            break;
        case 'c':
            count = 0;
            break;
        case 'r':
            count = 0;
            hal_usb_replug(BOARD_HOST);
            break;
        case 'm':
            count = 0;
            IO_MUX_GPIO(18) |= INPUT_ENABLE;
            IO_MUX_GPIO(19) |= INPUT_ENABLE;
            hal_usb_replug(BOARD_HOST);
            SYSTEM_PERIP_CLK_EN0 &= ~USB_CLOCK;
            watch_wires();
            SYSTEM_PERIP_CLK_EN0 |= USB_CLOCK;
            hal_usb_replug(BOARD_HOST);
            break;
        default:
            break;
        }
    }
}
