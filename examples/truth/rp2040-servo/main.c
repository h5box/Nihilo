/* A ring of eight lights on the first real board, and then a small servo, both by the page of `nihilo dev` and only
 * while a person holds a button. It writes no flash and drives three pins: the servo's signal, the ring and the light
 * of the board. DS is the datasheet of the RP2040.
 *
 * A pulse is one word for a machine of PIO1, which has no other way to make one. This program puts a word there every
 * 20 ms while somebody may order something, so that the pulses end with the button, with the cable, and with this
 * program if it hangs. A hobby servo without pulses lets go. */
#include "board.h"
#include "hal.h"
#include "hal_usb.h"
#include "live.h"
#include "rp2040.h"
#include "ws2812.h"

/* us of a pulse. What no order gets past is WIDE_*: the ends of a servo's travel are not known, and beyond them it
 * works against its own stop. NARROW_* is what it takes at first, some degrees. */
enum { MIDDLE = 1500, NARROW_LEAST = 1450, NARROW_MOST = 1550, WIDE_LEAST = 1200, WIDE_MOST = 1800 };
/* The ring. Of a light at full brightness each colour takes 20 mA in the oldest ones, and a dark light takes about 1
 * mA, an estimate for want of a datasheet. All of them together stay below MOST_UA, whatever is asked for. */
enum { RING = 8, BRIGHTEST = 16, COLOUR_UA = 20000, DARK_UA = 1000, MOST_UA = 40000 };
enum {
    PERIOD_MS = 20,
    STEP_US = 5, /* from one pulse to the next: 250 us in a second */
    AT_ONCE = 64 /* bytes, a packet of USB */
};

/* DS 3.7, of machine 0 */
#define PIO1 0x50300000u
#define PIO_CTRL (PIO1 + 0x00)
#define PIO_FSTAT (PIO1 + 0x04)
#define PIO_TXF (PIO1 + 0x10)
#define PIO_CODE(n) (PIO1 + 0x48 + 4 * (n))
#define PIO_CLKDIV (PIO1 + 0xc8)
#define PIO_EXECCTRL (PIO1 + 0xcc)
#define PIO_SHIFTCTRL (PIO1 + 0xd0)
#define PIO_INSTR (PIO1 + 0xd8)
#define PIO_PINCTRL (PIO1 + 0xdc)
#define TX_EMPTY BIT(24) /* in FSTAT */
#define TO_THE_RIGHT BIT(19)
enum { FUNCTION_PIO1 = 7 };

static const live_channel SAYS[] = {
    {"pulse", "s", 1000000}, {"target", "s", 1000000}, {"orders", "", 1}, {"refused", "", 1}, {"lost", "", 1}};
enum { CHANNELS = sizeof SAYS / sizeof *SAYS };

/* What it takes now. */
static live_number takes[] = {{"pulse", "us", 1, NARROW_LEAST, NARROW_MOST}};

static const char REFUSED[] = "refused: free, wide, narrow, or a colour\n";

static uint8_t room[1024];
static live on_cable;

static void put(void *to, const uint8_t *bytes, size_t n) {
    (void)to;
    hal_usb_write(BOARD_HOST, bytes, n);
}

/* DS 3.4, a tick is 1 us. Of a word it takes 11 bits, so that no pulse is ever longer than 2.05 ms, whatever stands in
 * the word. */
static void pulses_begin(void) {
    static const uint16_t PROGRAM[] = {
        0x80a0,     /* pull: low until there is a word */
        0x602b,     /* out x, 11 */
        0xe001,     /* set pins, 1 */
        0x0040 | 3, /* 3: jmp x--, 3 */
        0xe000,     /* set pins, 0 */
    };
    enum { LAST = sizeof PROGRAM / sizeof *PROGRAM - 1 };
    block_on(RESET_PIO1);
    for (uint32_t i = 0; i <= LAST; i++)
        io_put(PIO_CODE(i), PROGRAM[i]);
    io_put(PIO_CLKDIV, PER_US << 16);
    io_put(PIO_EXECCTRL, LAST << 12);
    io_put(PIO_SHIFTCTRL, TO_THE_RIGHT);
    io_put(PIO_PINCTRL, 1u << 26 | (uint32_t)BOARD_SERVO << 5);
    io_put(PIO_INSTR, 0xe000); /* set pins, 0 */
    io_put(PIO_INSTR, 0xe081); /* set pindirs, 1 */
    pin_function(BOARD_SERVO, FUNCTION_PIO1, NO_PULL);
    io_put(PIO_CTRL, 1);
}

/* One, and none behind it. The limits stand here once more, whatever was ordered and by whom. */
static void pulse(int32_t us) {
    if (us < WIDE_LEAST || us > WIDE_MOST || !(io_get(PIO_FSTAT) & TX_EMPTY))
        return;
    io_put(PIO_TXF, (uint32_t)us - 2); /* `set` is a tick, and `jmp` one more than there are in x */
}

typedef struct {
    int32_t at;     /* the last pulse, or the one that would come first */
    int32_t target; /* 0: none, and the servo is free */
    int32_t orders, refused;
    ws2812_color colour; /* of the whole ring, if there is no pulse */
} motion;

static void reaches(int32_t least, int32_t most) {
    takes[0].least = least;
    takes[0].most = most;
    live_changed(&on_cable, 0);
}

static bool is(const char *text, const char *word) {
    while (*word && *text == *word)
        text++, word++;
    return !*text && !*word;
}

/* What the ring is told, in uA. */
static uint32_t takes_ua(const ws2812_color *ring) {
    uint32_t sum = 0;
    for (int i = 0; i < RING; i++)
        sum += ring[i].red + ring[i].green + ring[i].blue;
    return RING * DARK_UA + sum * COLOUR_UA / 255;
}

/* The one place at which something gets to the ring. */
static void ring_shows(const ws2812_color *wanted) {
    static ws2812_color shown[RING];
    static bool begun;
    ws2812_color ring[RING];
    bool same = begun;
    for (int i = 0; i < RING; i++) {
        const ws2812_color *w = &wanted[i];
        ring[i] = (ws2812_color){w->red > BRIGHTEST ? BRIGHTEST : w->red, w->green > BRIGHTEST ? BRIGHTEST : w->green,
                                 w->blue > BRIGHTEST ? BRIGHTEST : w->blue};
    }
    while (takes_ua(ring) > MOST_UA)
        for (int i = 0; i < RING; i++)
            ring[i] = (ws2812_color){ring[i].red * 7 / 8, ring[i].green * 7 / 8, ring[i].blue * 7 / 8};
    for (int i = 0; i < RING; i++) {
        same = same && ring[i].red == shown[i].red && ring[i].green == shown[i].green && ring[i].blue == shown[i].blue;
        shown[i] = ring[i];
    }
    if (!same)
        begun = !ws2812_show(BOARD_RING, ring, RING, 255);
}

/* A hand of red: the first light at the shortest pulse, the last one at the longest, and between two lights both. */
static void ring_points(int32_t us) {
    ws2812_color ring[RING] = {0};
    int32_t place = (us - WIDE_LEAST) * (RING - 1) * 256 / (WIDE_MOST - WIDE_LEAST);
    for (int32_t i = 0; i < RING; i++) {
        int32_t off = place > 256 * i ? place - 256 * i : 256 * i - place;
        ring[i].red = (uint8_t)(off < 256 ? (256 - off) * BRIGHTEST / 256 : 0);
    }
    ring_shows(ring);
}

static void ring_is(ws2812_color c) {
    ring_shows((ws2812_color[RING]){c, c, c, c, c, c, c, c});
}

static bool is_colour(const char *order, ws2812_color *c) {
    enum { B = BRIGHTEST };
    static const struct {
        const char *word;
        ws2812_color c;
    } ALL[] = {
        {"red", {B, 0, 0}}, {"green", {0, B, 0}}, {"blue", {0, 0, B}}, {"white", {B, B, B}}, {"dark", {0, 0, 0}}};
    for (size_t i = 0; i < sizeof ALL / sizeof *ALL; i++)
        if (is(order, ALL[i].word)) {
            *c = ALL[i].c;
            return true;
        }
    return false;
}

static void obeys(motion *m, const char *order) {
    if (is(order, "free")) {
        m->target = 0;
    } else if (is(order, "wide")) {
        reaches(WIDE_LEAST, WIDE_MOST);
    } else if (is(order, "narrow")) {
        m->target = 0;
        reaches(NARROW_LEAST, NARROW_MOST);
    } else if (is_colour(order, &m->colour)) {
        m->target = 0;
    } else {
        m->refused++;
        live_text(&on_cable, REFUSED, sizeof REFUSED - 1);
        return;
    }
    m->orders++;
}

/* The next pulse, or 0. */
static int32_t steps(motion *m) {
    if (!m->target)
        return 0;
    int32_t way = m->target - m->at;
    m->at += way > STEP_US ? STEP_US : way < -STEP_US ? -STEP_US : way;
    return m->at;
}

int main(void) {
    static motion servo = {.at = MIDDLE};
    pulses_begin();
    hal_usb_init(BOARD_HOST);
    ws2812_show(BOARD_LIGHT, &(ws2812_color){0, 0, 0}, 1, 12);
    if (!live_begin(&on_cable, &(live_setup){.says = SAYS,
                                             .channels = CHANNELS,
                                             .takes = takes,
                                             .numbers = 1,
                                             .text = true,
                                             .room = room,
                                             .bytes = sizeof room,
                                             .at_once = AT_ONCE,
                                             .put = put}))
        return 1;
    char order[LIVE_ORDER + 1];
    size_t length = 0;
    bool lit = false;
    for (uint32_t next = hal_millis();; hal_idle()) {
        for (int c; (c = hal_usb_get(BOARD_HOST)) >= 0;)
            live_byte(&on_cable, (uint8_t)c);
        for (int c; (c = live_get(&on_cable)) >= 0;)
            if (c > ' ')
                order[length++] = (char)c;
        if (length) {
            order[length] = 0;
            length = 0;
            obeys(&servo, order);
        }
        if (live_told(&on_cable, 0, &servo.target))
            servo.orders++;
        /* Nobody holds the button any more, and whoever presses it again has to say anew where to. */
        if (!live_ordered(&on_cable)) {
            servo.target = 0;
            servo.colour = (ws2812_color){0, 0, 0};
        }
        if ((int32_t)(hal_millis() - next) >= 0) {
            int32_t us = steps(&servo);
            if (us) {
                pulse(us);
                ring_points(us);
            } else {
                ring_is(servo.colour);
            }
            /* After a delay it does not hurry. */
            next = hal_millis() + PERIOD_MS;
            if (lit != (us != 0)) {
                lit = us != 0;
                ws2812_show(BOARD_LIGHT, &(ws2812_color){0, lit ? 255 : 0, 0}, 1, 12);
            }
            /* What is said before a computer has found the device would be lost, and with it who this is. */
            if (hal_usb_connected(BOARD_HOST))
                live_row(&on_cable,
                         (int32_t[]){us, servo.target, servo.orders, servo.refused, (int32_t)live_lost(&on_cable)});
        }
        if (hal_usb_connected(BOARD_HOST))
            live_beat(&on_cable);
    }
}
