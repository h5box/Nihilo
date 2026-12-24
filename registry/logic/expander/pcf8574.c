/* NXP PCF8574, after its data sheet, Rev. 5.
 *
 * One register: a 0 pulls the pin to ground, a 1 leaves it to a weak pull-up, and then it can be
 * read. INT is low while an input differs from what was there when the port was last read or
 * written. Left out: the stronger pull-up for one bit after a 1 has been written. */
#include "nh_model.h"

/* Longest time from the port to INT, and from a write to the port. */
#define SETTLING (4 * NH_US)

static const int pins[8] = {PIN_P0, PIN_P1, PIN_P2, PIN_P3, PIN_P4, PIN_P5, PIN_P6, PIN_P7};

typedef struct chip {
    uint8_t out, known;
    bool written; /* since the last wake() */
} chip;

static uint8_t inputs(nh_part *p) {
    uint8_t bits = 0;
    for (int i = 0; i < 8; i++)
        bits |= (uint8_t)(nh_level(p, pins[i]) << i);
    return bits;
}

static void show(nh_part *p, const chip *c) {
    for (int i = 0; i < 8; i++) {
        nh_drive(p, pins[i], c->out >> i & 1 ? NH_Z : NH_LOW);
        nh_pull(p, pins[i], c->out >> i & 1 ? NH_HIGH : NH_Z);
    }
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    if (nh_level(p, PIN_A0) || nh_level(p, PIN_A1) || nh_level(p, PIN_A2))
        nh_fault(p, "an address pin is high: this part is described with the address 0x20, all three low");
    c->out = c->known = 0xff;
    nh_load(p, PIN_VCC, 2.5e-6);
    show(p, c);
    nh_wake_at(p, nh_now(p) + SETTLING);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state, (void)high;
    if (pin != PIN_SCL && pin != PIN_SDA)
        nh_wake_at(p, nh_now(p) + SETTLING);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->written)
        c->known = inputs(p);
    c->written = false;
    nh_drive(p, PIN_INT, inputs(p) == c->known ? NH_Z : NH_LOW);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    (void)p, (void)state, (void)port, (void)read;
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    c->out = byte;
    c->written = true;
    show(p, c);
    nh_drive(p, PIN_INT, NH_Z);
    nh_wake_at(p, nh_now(p) + SETTLING);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)port;
    c->known = inputs(p);
    nh_drive(p, PIN_INT, NH_Z);
    return c->known;
}

const nh_model pcf8574 = {
    .name = "pcf8574",
    .state_size = sizeof(chip),
    .power = power,
    .edge = edge,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
