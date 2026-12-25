/* ROHM BH1750FVI, after its technical note, 2011.11 - Rev.D.
 *
 * Left out: noise, the dark counts (0 to 3), the colour of the light, and a second reset by
 * DVI while VCC stays. What the note does not say, and is an estimate: that a new command
 * ends a measurement that runs, and that the coarse mode counts in steps of four. */
#include "nh_model.h"

enum { OFF, ON, RESET = 7, AGAIN_AND_AGAIN = 0x10, ONCE = 0x20 };
enum { FINE = 0, FINEST = 1, COARSE = 3 }; /* the last two bits */

#define OFF_AMPS 0.01e-6
#define ON_AMPS 120e-6
#define LOOK (100 * NH_US)

typedef struct chip {
    nh_time done; /* of a measurement, or when to look at DVI again */
    uint16_t counts;
    uint8_t how, times; /* a command that measures, or 0; the register MTreg */
    uint8_t sent;
    bool listens, on, writing;
} chip;

static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

static void update(nh_part *p, chip *c) {
    nh_load(p, PIN_VCC, c->on ? ON_AMPS : OFF_AMPS);
    nh_wake_at(p, c->done);
}

static void measure(nh_part *p, chip *c) {
    double slow = knob(p, STIM_SLOWNESS, 0, 1);
    double ms = (c->how & 3) == COARSE ? 16 + 8 * slow : 120 + 60 * slow;
    c->done = nh_now(p) + (nh_time)(ms * c->times / 69 * NH_MS);
}

static void finish(nh_part *p, chip *c) {
    /* 1.2 counts for a lux, from 0.96 to 1.44. */
    double counts = knob(p, STIM_LIGHT, 0, 200000) * 1.2 * (1 + 0.2 * knob(p, STIM_DEVIATION, -3, 3)) * c->times / 69;
    if ((c->how & 3) == FINEST)
        counts *= 2;
    c->counts = (uint16_t)(counts < 65535 ? counts : 65535);
    if ((c->how & 3) == COARSE)
        c->counts &= 0xfffc;
    if (c->how & ONCE) {
        c->how = 0;
        c->on = false;
        c->done = NH_NEVER;
    } else {
        measure(p, c);
    }
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    c->times = 69;
    if (nh_volts(p, PIN_DVI) > 0.4)
        nh_fault(p, "DVI is not low when VCC has come: this is its reset, without it nobody knows how it starts; 1 "
                    "kohm from VCC and 1 uF to ground at DVI do it");
    c->done = nh_now(p) + LOOK;
    update(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->listens) {
        finish(p, c);
    } else {
        c->listens = nh_volts(p, PIN_DVI) >= 1.65;
        c->done = c->listens ? NH_NEVER : nh_now(p) + LOOK;
    }
    update(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)p, (void)port;
    c->writing = !read;
    c->sent = 0;
    return c->listens;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (!c->writing) {
        nh_note(p, "0x%02x after a command: it takes one in each transfer", byte);
        return false;
    }
    c->writing = false;
    unsigned how = byte & 0xf0, fine = byte & 0x0f;
    if (byte == OFF || byte == ON) {
        c->on = byte == ON;
        c->how = 0;
        c->done = NH_NEVER;
    } else if (byte == RESET) {
        if (c->on)
            c->counts = 0;
        else
            nh_note(p, "the reset command does nothing while it is off");
    } else if ((how == AGAIN_AND_AGAIN || how == ONCE) && (fine == FINE || fine == FINEST || fine == COARSE)) {
        c->on = true;
        c->how = byte;
        measure(p, c);
    } else if ((byte & 0xf8) == 0x40) {
        c->times = (uint8_t)((c->times & 0x1f) | (byte & 7) << 5);
    } else if ((byte & 0xe0) == 0x60) {
        c->times = (uint8_t)((c->times & 0xe0) | (byte & 0x1f));
        if (c->times < 31 || c->times == 255)
            nh_fault(p, "MTreg is %d, and has to be from 31 to 254", c->times);
    } else {
        nh_fault(p, "0x%02x is no command: the note says not to send others", byte);
    }
    update(p, c);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)p, (void)port;
    switch (c->sent++) {
    case 0:
        return (uint8_t)(c->counts >> 8);
    case 1:
        return (uint8_t)c->counts;
    }
    c->sent = 2;
    return 0xff;
}

const nh_model bh1750 = {
    .name = "bh1750",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
