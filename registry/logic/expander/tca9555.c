/* TI TCA9555 and TCA9535, after SCPS200E and SCPS201F. They differ in resistors from the port to
 * the supply, which are elements of the part.
 *
 * INT is low while a pin that is an input differs from what the last read of its port gave; at
 * power-up that is what the pins are then, about which the documents say nothing. */
#include "nh_model.h"

/* Longest time from the port to INT. */
#define SETTLING (4 * NH_US)
enum { INPUT, OUTPUT, INVERTED, DIRECTION }; /* two bytes of each; a 1 of DIRECTION is an input */

static const int pins[16] = {PIN_P00, PIN_P01, PIN_P02, PIN_P03, PIN_P04, PIN_P05, PIN_P06, PIN_P07,
                             PIN_P10, PIN_P11, PIN_P12, PIN_P13, PIN_P14, PIN_P15, PIN_P16, PIN_P17};

typedef struct chip {
    uint8_t reg[8]; /* INPUT: what the last read gave, before it was inverted */
    uint8_t at;     /* the register that comes next */
    bool commanded, told;
} chip;

static uint8_t inputs(nh_part *p, int port) {
    uint8_t bits = 0;
    for (int i = 0; i < 8; i++)
        bits |= (uint8_t)(nh_level(p, pins[8 * port + i]) << i);
    return bits;
}

static void show(nh_part *p, const chip *c) {
    for (int i = 0; i < 16; i++) {
        bool input = c->reg[2 * DIRECTION + i / 8] >> i % 8 & 1, high = c->reg[2 * OUTPUT + i / 8] >> i % 8 & 1;
        nh_drive(p, pins[i], input ? NH_Z : high ? NH_HIGH : NH_LOW);
    }
}

static void signal(nh_part *p, const chip *c) {
    bool differs = false;
    for (int port = 0; port < 2; port++)
        differs |= (inputs(p, port) ^ c->reg[2 * INPUT + port]) & c->reg[2 * DIRECTION + port];
    nh_drive(p, PIN_INT, differs ? NH_LOW : NH_Z);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    if (nh_level(p, PIN_A0) || nh_level(p, PIN_A1) || nh_level(p, PIN_A2))
        nh_fault(p, "an address pin is high: this part is described with the address 0x20, all three low");
    for (int port = 0; port < 2; port++) {
        c->reg[2 * INPUT + port] = inputs(p, port);
        c->reg[2 * OUTPUT + port] = c->reg[2 * DIRECTION + port] = 0xff;
        c->reg[2 * INVERTED + port] = 0;
    }
    nh_load(p, PIN_VCC, 1e-6);
    show(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)state, (void)high;
    if (pin != PIN_SCL && pin != PIN_SDA)
        nh_wake_at(p, nh_now(p) + SETTLING);
}

static void wake(nh_part *p, void *state) {
    signal(p, state);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)p, (void)port, (void)read;
    c->commanded = false;
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (!c->commanded) {
        if (byte > 7 && !c->told) {
            nh_note(p, "command 0x%02x, and there are eight, 0x00 to 0x07: here it counts as 0x%02x", byte, byte & 7);
            c->told = true;
        }
        c->at = byte & 7;
        c->commanded = true;
        return true;
    }
    if (c->at / 2 != INPUT)
        c->reg[c->at] = byte;
    c->at ^= 1; /* on to the other port and back */
    show(p, c);
    nh_wake_at(p, nh_now(p) + SETTLING);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    uint8_t at = c->at;
    (void)port;
    c->at ^= 1;
    if (at / 2 != INPUT)
        return c->reg[at];
    c->reg[at] = inputs(p, at & 1);
    signal(p, c);
    return c->reg[at] ^ c->reg[2 * INVERTED + (at & 1)];
}

const nh_model tca9555 = {
    .name = "tca9555",
    .state_size = sizeof(chip),
    .power = power,
    .edge = edge,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
