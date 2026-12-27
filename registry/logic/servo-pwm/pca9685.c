/* NXP PCA9685, after its data sheet rev. 4, chapter 7.
 *
 * Every edge of an output comes at its count. New counts take effect when the counter is back at 0,
 * so no pulse is cut. The document does not say what the outputs do while the oscillator sleeps;
 * here they are off, and after it they stay off until RESTART or new counts.
 *
 * Left out: EXTCLK, whose bit is a fault. */
#include "nh_model.h"
#include <string.h>

#define OUTPUTS 16
#define COUNTS 4096
#define OSCILLATOR 25e6
#define STARTING (500 * NH_US)
enum { MODE1 = 0x00, MODE2 = 0x01, FIRST = 0x06, LAST = 0x45, ALL = 0xfa, PRESCALE = 0xfe };
enum { RESTART = 0x80, EXTCLK = 0x40, INCREMENT = 0x20, SLEEP = 0x10 };
enum { INVERT = 0x10, ON_ACK = 0x08, TOTEM = 0x04 };
enum { FULL = 0x1000, COUNT = 0x0fff };

static const int outputs[OUTPUTS] = {PIN_LED0,  PIN_LED1,  PIN_LED2,  PIN_LED3, PIN_LED4,  PIN_LED5,
                                     PIN_LED6,  PIN_LED7,  PIN_LED8,  PIN_LED9, PIN_LED10, PIN_LED11,
                                     PIN_LED12, PIN_LED13, PIN_LED14, PIN_LED15};

typedef struct chip {
    uint8_t reg[256];
    struct {
        uint16_t on, off;
    } next[OUTPUTS], now[OUTPUTS]; /* taken over at the STOP, and what the counter is compared with */
    uint16_t touched;              /* outputs written since the last STOP or, with ON_ACK, whole set */
    uint8_t parts[OUTPUTS];        /* which of its four bytes have come */
    uint8_t at;
    bool commanded, running, resting; /* resting: slept with outputs at work, waits for RESTART */
    nh_time ready;                    /* the oscillator is up */
    nh_time cycle;                    /* when the counter was 0 */
} chip;

static nh_time tick(const chip *c) {
    return (nh_time)((double)NH_S / OSCILLATOR * (c->reg[PRESCALE] + 1) + 0.5);
}

static bool lit(const chip *c, int i, int count) {
    int on = c->now[i].on, off = c->now[i].off;
    if (off & FULL)
        return false;
    if (on & FULL)
        return true;
    return on < off ? count >= on && count < off : on > off && (count >= on || count < off);
}

static void show(nh_part *p, const chip *c, int count) {
    uint8_t mode = c->reg[MODE2];
    for (int i = 0; i < OUTPUTS; i++) {
        nh_out high = mode & TOTEM ? NH_HIGH : NH_Z, drive;
        if (nh_level(p, PIN_OE))
            drive = mode & 2 ? NH_Z : mode & 1 ? high : NH_LOW;
        else
            drive = (c->running && lit(c, i, count)) != !!(mode & INVERT) ? high : NH_LOW;
        nh_drive(p, outputs[i], drive);
    }
}

static int count_now(const nh_part *p, const chip *c) {
    return c->running ? (int)((nh_now(p) - c->cycle) / tick(c)) : 0;
}

/* The next count at which an output changes, or the end of the cycle. */
static void plan(nh_part *p, const chip *c, int count) {
    int next = COUNTS;
    bool any = false;
    for (int i = 0; i < OUTPUTS; i++) {
        int on = c->now[i].on, off = c->now[i].off;
        any |= !(off & FULL) && !(on & FULL);
        if (off & FULL || on & FULL || on == off)
            continue;
        next = on > count && on < next ? on : next;
        next = off > count && off < next ? off : next;
    }
    if (any || memcmp(c->now, c->next, sizeof c->now))
        nh_wake_at(p, c->cycle + tick(c) * (nh_time)next);
}

static bool idle(const chip *c) {
    for (int i = 0; i < OUTPUTS; i++)
        if (!(c->now[i].off & FULL))
            return false;
    return true;
}

static void start_cycle(nh_part *p, chip *c) {
    memcpy(c->now, c->next, sizeof c->now);
    c->cycle = nh_now(p);
    show(p, c, 0);
    plan(p, c, 0);
}

static void start(nh_part *p, chip *c) {
    if (c->running || c->resting || c->reg[MODE1] & SLEEP)
        return;
    if (nh_now(p) < c->ready) {
        nh_wake_at(p, c->ready);
        return;
    }
    c->running = true;
    start_cycle(p, c);
}

static void take(nh_part *p, chip *c, uint16_t which) {
    for (int i = 0; i < OUTPUTS; i++) {
        if (!(which >> i & 1))
            continue;
        const uint8_t *r = &c->reg[FIRST + 4 * i];
        c->next[i].on = (uint16_t)(r[0] | r[1] << 8);
        c->next[i].off = (uint16_t)(r[2] | r[3] << 8);
        if (!((c->next[i].on | c->next[i].off) & FULL) && c->next[i].on == c->next[i].off)
            nh_note(p, "LED%d has the same count for on and off, %d, which the data sheet forbids", i, c->next[i].on);
    }
    if (!which)
        return;
    c->resting = false;
    c->reg[MODE1] &= (uint8_t)~RESTART;
    if (!c->running)
        start(p, c);
    else if (idle(c)) /* the counter stands until an output needs it */
        start_cycle(p, c);
    else
        plan(p, c, count_now(p, c));
}

static void reset(nh_part *p, chip *c) {
    memset(c, 0, sizeof *c);
    c->reg[MODE1] = SLEEP | 1;
    c->reg[MODE2] = TOTEM;
    c->reg[2] = 0xe2;
    c->reg[3] = 0xe4;
    c->reg[4] = 0xe8;
    c->reg[5] = 0xe0;
    c->reg[PRESCALE] = 0x1e;
    for (int i = 0; i < OUTPUTS; i++) {
        c->reg[FIRST + 4 * i + 3] = FULL >> 8;
        c->now[i].off = c->next[i].off = FULL;
    }
    nh_load(p, PIN_VDD, 2.2e-6);
    show(p, c, 0);
}

static void power(nh_part *p, void *state, bool on) {
    static const int address[] = {PIN_A0, PIN_A1, PIN_A2, PIN_A3, PIN_A4, PIN_A5};
    if (!on)
        return;
    for (int i = 0; i < 6; i++)
        if (nh_level(p, address[i]))
            nh_fault(p, "A%d is high: this part is described with the address 0x40, all six low", i);
    reset(p, state);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (!c->running) {
        start(p, c);
        return;
    }
    int count = count_now(p, c);
    if (count >= COUNTS) {
        start_cycle(p, c);
        return;
    }
    show(p, c, count);
    plan(p, c, count);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)high;
    if (pin == PIN_OE)
        show(p, state, count_now(p, state));
}

static void set_mode1(nh_part *p, chip *c, uint8_t value) {
    uint8_t old = c->reg[MODE1];
    if (value & EXTCLK)
        nh_fault(p, "EXTCLK is set, and the clock at that pin is not part of this simulation");
    c->reg[MODE1] = (uint8_t)((value & ~(RESTART | EXTCLK)) | (old & RESTART));
    if (value & SLEEP && !(old & SLEEP)) {
        if (c->running && !idle(c)) {
            c->reg[MODE1] |= RESTART;
            c->resting = true;
        }
        c->running = false;
        nh_load(p, PIN_VDD, 2.2e-6);
        show(p, c, 0);
    }
    if (!(value & SLEEP) && old & SLEEP) {
        c->ready = nh_now(p) + STARTING;
        nh_load(p, PIN_VDD, 6e-3);
        start(p, c);
    }
    if (value & RESTART && old & RESTART) {
        if (value & SLEEP || nh_now(p) < c->ready)
            nh_note(p, "RESTART comes before the oscillator has run for 500 us");
        c->reg[MODE1] &= (uint8_t)~RESTART;
        c->resting = false;
        start(p, c);
    }
}

static void put(nh_part *p, chip *c, uint8_t at, uint8_t value) {
    if (at >= ALL && at < PRESCALE) {
        for (int i = 0; i < OUTPUTS; i++)
            put(p, c, (uint8_t)(FIRST + 4 * i + (at - ALL)), value);
    } else if (at >= FIRST && at <= LAST) {
        int i = (at - FIRST) / 4;
        c->reg[at] = (at - FIRST) & 1 ? value & 0x1f : value;
        c->parts[i] |= (uint8_t)(1 << (at - FIRST) % 4);
        if (!(c->reg[MODE2] & ON_ACK)) {
            c->touched |= (uint16_t)(1 << i);
        } else if (c->parts[i] == 0xf) {
            c->parts[i] = 0;
            take(p, c, (uint16_t)(1 << i));
        }
    } else if (at == MODE1) {
        set_mode1(p, c, value);
    } else if (at == MODE2) {
        c->reg[at] = value & 0x1f;
        show(p, c, count_now(p, c));
    } else if (at < FIRST) {
        c->reg[at] = value & 0xfe;
    } else if (at == PRESCALE) {
        if (c->reg[MODE1] & SLEEP)
            c->reg[at] = value < 3 ? 3 : value;
        else
            nh_note(p, "PRE_SCALE is written while the oscillator runs, and that has no effect");
    } else {
        nh_note(p, "a write to register 0x%02x, which is not for use", at);
    }
}

static void onward(chip *c) {
    if (c->reg[MODE1] & INCREMENT)
        c->at = c->at == LAST ? MODE1 : (uint8_t)(c->at + 1);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)p, (void)port, (void)read;
    c->commanded = false;
    return true;
}

/* Registers 2 to 5: three for groups, bits 3 to 1 of MODE1, and one for all chips of the kind, bit 0, on from the
 * start. */
static bool i2c_also(nh_part *p, void *state, int port, uint8_t address) {
    const chip *c = state;
    (void)p, (void)port;
    for (int i = 0; i < 4; i++)
        if (c->reg[MODE1] >> (3 - i) & 1 && c->reg[2 + i] >> 1 == address)
            return true;
    return false;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (!c->commanded) {
        c->at = byte;
        c->commanded = true;
        return true;
    }
    uint8_t at = c->at;
    onward(c); /* before, for a write to MODE1 can end the increment */
    put(p, c, at, byte);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    uint8_t at = c->at;
    (void)p, (void)port;
    onward(c);
    return c->reg[at];
}

static void i2c_stop(nh_part *p, void *state, int port) {
    chip *c = state;
    uint16_t touched = c->touched;
    (void)port;
    c->touched = 0;
    if (touched)
        take(p, c, touched);
}

/* The software reset. */
static bool i2c_general(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    if (byte != 0x06)
        return false;
    reset(p, state);
    return true;
}

const nh_model pca9685 = {
    .name = "pca9685",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
    .i2c_general = i2c_general,
    .i2c_also = i2c_also,
};
