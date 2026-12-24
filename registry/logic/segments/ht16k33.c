/* Holtek HT16K33A with 20 pins, after its datasheet Rev. 1.11.
 *
 * A frame is eight digits of 1056 us and as long a look at the keys. What the display memory holds after
 * power-up the document does not say, only that it has to be cleared: here it is a pattern, so that whoever
 * forgets sees it. A key that wakes the chip is noticed within 10 ms, for the document gives no time. */
#include "nh_model.h"
#include <string.h>

#define US(p, t) ((nh_time)((t) * (double)NH_US / (1 + nh_stimulus(p, STIM_TEMPO))))
#define LOOK (10 * NH_MS)
#define SOURCE 30e-3
#define DOWN 250e3
#define OPEN 1e9
enum { KEYS = 0x40, FLAG = 0x60 };
enum { STANDBY, LIGHT, DARK, GAP, SETTLE, SCAN }; /* what the next wake() ends */

static const int lows[8] = {ELEM_COM0_LOW_CLOSED, ELEM_COM1_LOW_CLOSED, ELEM_COM2_LOW_CLOSED, ELEM_COM3_LOW_CLOSED,
                            ELEM_COM4_LOW_CLOSED, ELEM_COM5_LOW_CLOSED, ELEM_COM6_LOW_CLOSED, ELEM_COM7_LOW_CLOSED};
static const int highs[4] = {ELEM_COM0_HIGH_CLOSED, ELEM_COM1_HIGH_CLOSED, ELEM_COM2_HIGH_CLOSED,
                             ELEM_COM3_HIGH_CLOSED};
static const int amps[8] = {ELEM_ROW0_AMPS, ELEM_ROW1_AMPS, ELEM_ROW2_AMPS, ELEM_ROW3_AMPS,
                            ELEM_ROW4_AMPS, ELEM_ROW5_AMPS, ELEM_ROW6_AMPS, ELEM_ROW7_AMPS};
static const int downs[8] = {ELEM_DOWN0_OHMS, ELEM_DOWN1_OHMS, ELEM_DOWN2_OHMS, ELEM_DOWN3_OHMS,
                             ELEM_DOWN4_OHMS, ELEM_DOWN5_OHMS, ELEM_DOWN6_OHMS, ELEM_DOWN7_OHMS};
static const int rows[8] = {PIN_ROW0, PIN_ROW1, PIN_ROW2, PIN_ROW3, PIN_ROW4, PIN_ROW5, PIN_ROW6, PIN_ROW7};

typedef struct chip {
    uint8_t ram[16], keys[3], now[3], last[3], known[3];
    uint8_t display, pin, dimming, at;
    bool awake, flag, command, told;
    uint8_t phase, step; /* a digit, or a line of keys */
    nh_time awake_since;
} chip;

static bool calls(const chip *c) {
    return c->pin & 1;
}

static void row(nh_part *p, int i, bool on) {
    nh_tune(p, amps[i], on ? SOURCE : 0);
}

/* The pin that calls for keys. */
static void call(nh_part *p, const chip *c) {
    bool high = c->flag == (c->pin >> 1 & 1);
    nh_tune(p, ELEM_INT_LOW_CLOSED, calls(c) && !high);
    if (calls(c))
        row(p, 7, high);
}

static void digit(nh_part *p, const chip *c, uint8_t what, bool low) {
    for (int i = 0; i < 8; i++)
        nh_tune(p, lows[i], low && i == c->step);
    for (int i = 0; i < (calls(c) ? 7 : 8); i++)
        row(p, i, what >> i & 1);
}

static void listen(nh_part *p, const chip *c, bool on) {
    for (int i = 0; i < 8; i++)
        nh_tune(p, downs[i], on && !(i == 7 && calls(c)) ? DOWN : OPEN);
}

static uint8_t pressed(nh_part *p, const chip *c) {
    uint8_t k = 0;
    for (int i = 0; i < (calls(c) ? 7 : 8); i++)
        if (nh_volts(p, rows[i]) > nh_volts(p, PIN_VDD) / 2)
            k |= (uint8_t)(1 << i);
    return k;
}

static bool shines(nh_part *p, const chip *c) {
    static const nh_time half[4] = {NH_S, NH_S / 4, NH_S / 2, NH_S};
    int blink = c->display >> 1 & 3;
    return c->display & 1 && (!blink || (nh_now(p) - c->awake_since) / half[blink] % 2 == 0);
}

static void begin(nh_part *p, chip *c) {
    if (c->step < 8) {
        bool on = shines(p, c);
        digit(p, c, on ? c->ram[2 * c->step] : 0, on);
        c->phase = LIGHT;
        nh_wake_at(p, nh_now(p) + US(p, 64 * (c->dimming + 1)));
    } else {
        listen(p, c, true);
        c->step = 0;
        c->phase = SETTLE;
        nh_wake_at(p, nh_now(p) + US(p, 16));
    }
}

/* Standby: all rows are inputs, and a key pulls one up. */
static void rest(nh_part *p, chip *c) {
    c->awake = false;
    c->flag = false;
    memset(c->keys, 0, sizeof c->keys);
    memset(c->last, 0, sizeof c->last);
    memset(c->known, 0, sizeof c->known);
    digit(p, c, 0, false);
    listen(p, c, true);
    call(p, c);
    for (int i = 0; i < 4; i++)
        nh_tune(p, highs[i], 1);
    nh_load(p, PIN_VDD, 1e-6);
    c->phase = STANDBY;
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void rise(nh_part *p, chip *c) {
    c->awake = true;
    c->awake_since = nh_now(p);
    for (int i = 0; i < 4; i++)
        nh_tune(p, highs[i], 0);
    listen(p, c, false);
    nh_load(p, PIN_VDD, 1e-3);
    c->step = 0;
    begin(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    for (int i = 0; i < 16; i++)
        c->ram[i] = i & 2 ? 0xaa : 0x55;
    c->dimming = 15;
    rest(p, c);
}

/* A key counts when two looks in a row have seen it, and once until two have not. */
static void judge(nh_part *p, chip *c) {
    for (int i = 0; i < 3; i++) {
        uint8_t both = c->now[i] & c->last[i], fresh = both & (uint8_t)~c->known[i];
        c->keys[i] |= fresh;
        c->flag |= fresh != 0;
        c->known[i] = (uint8_t)((c->known[i] | both) & (c->now[i] | c->last[i]));
        c->last[i] = c->now[i];
    }
    call(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    switch (c->phase) {
    case STANDBY:
        if (pressed(p, c))
            rise(p, c);
        else
            nh_wake_at(p, nh_now(p) + LOOK);
        break;
    case LIGHT:
        /* The digit stays low for 16 us more than the longest pulse. */
        digit(p, c, 0, shines(p, c));
        c->phase = DARK;
        nh_wake_at(p, nh_now(p) + US(p, 1040 - 64 * (c->dimming + 1)));
        break;
    case DARK:
        digit(p, c, 0, false);
        c->phase = GAP;
        nh_wake_at(p, nh_now(p) + US(p, 16));
        break;
    case GAP:
        c->step++;
        begin(p, c);
        break;
    case SETTLE:
        if (c->step == 4) { /* the 16 us at the end */
            listen(p, c, false);
            judge(p, c);
            c->step = 0;
            begin(p, c);
            break;
        }
        nh_tune(p, highs[c->step], 1);
        c->phase = SCAN;
        nh_wake_at(p, nh_now(p) + US(p, 256));
        break;
    case SCAN:
        if (c->step)
            c->now[c->step - 1] = pressed(p, c);
        nh_tune(p, highs[c->step], 0);
        c->step++;
        if (c->step < 4) {
            nh_tune(p, highs[c->step], 1);
            nh_wake_at(p, nh_now(p) + US(p, 256));
        } else {
            c->phase = SETTLE;
            nh_wake_at(p, nh_now(p) + US(p, 16));
        }
        break;
    }
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)p, (void)port;
    c->command = !read;
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t in) {
    chip *c = state;
    (void)port;
    if (!c->awake && !(c->command && in >> 4 == 2)) {
        if (!c->told)
            nh_fault(p, "in standby only 0x21 counts, which starts the clock; this %02x is lost", in);
        c->told = true;
        c->command = false;
        return true;
    }
    if (!c->command) {
        if (c->at < 16) {
            c->ram[c->at] = in;
            c->at = (c->at + 1) & 15;
        }
        return true;
    }
    c->command = false;
    switch (in >> 4) {
    case 0x0:
    case 0x4:
    case 0x6:
        c->at = in;
        break;
    case 0x2:
        if (!(in & 1))
            rest(p, c);
        else if (!c->awake)
            rise(p, c);
        break;
    case 0x8:
        c->display = in & 7;
        break;
    case 0xa:
        c->pin = in & 3;
        if (!calls(c))
            row(p, 7, false);
        call(p, c);
        break;
    case 0xe:
        c->dimming = in & 15;
        break;
    }
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)port;
    if (c->at < 16) {
        uint8_t v = c->ram[c->at];
        c->at = (c->at + 1) & 15;
        return v;
    }
    if (c->at == FLAG)
        return c->flag ? 0xff : 0;
    if (c->at < KEYS || c->at > KEYS + 5)
        return 0;
    int i = c->at - KEYS;
    uint8_t v = i & 1 ? 0 : c->keys[i / 2]; /* K9 to K13 are not on this package */
    c->at = (uint8_t)(i == 5 ? KEYS : c->at + 1);
    if (i == 5) { /* all have been read */
        memset(c->keys, 0, sizeof c->keys);
        c->flag = false;
        call(p, c);
    }
    return v;
}

const nh_model ht16k33 = {
    .name = "ht16k33",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
