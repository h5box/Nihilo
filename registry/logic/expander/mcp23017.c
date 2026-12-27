/* Microchip MCP23017, after DS20001952D.
 *
 * What the document leaves open: an inverted pin (IPOL) reads inverted in GPIO and INTCAP, and is
 * compared with DEFVAL as it is on the pin. After an interrupt has been read, pins are compared
 * with what it had caught, so that a change in between makes the next one.
 *
 * Since June 2022 the document allows GPA7 and GPB7 to be outputs only, though they are inputs after a reset. */
#include "nh_model.h"

#include <string.h>

enum { IODIR, IPOL, GPINTEN, DEFVAL, INTCON, IOCON, GPPU, INTF, INTCAP, GPIO, OLAT, REGISTERS };
enum { BANK = 0x80, MIRROR = 0x40, NO_SEQUENCE = 0x20, OPEN_DRAIN = 0x04, INT_HIGH = 0x02, UNUSED = 0x01 };

static const int pins[2][8] = {
    {PIN_GPA0, PIN_GPA1, PIN_GPA2, PIN_GPA3, PIN_GPA4, PIN_GPA5, PIN_GPA6, PIN_GPA7},
    {PIN_GPB0, PIN_GPB1, PIN_GPB2, PIN_GPB3, PIN_GPB4, PIN_GPB5, PIN_GPB6, PIN_GPB7},
};
static const int ints[2] = {PIN_INTA, PIN_INTB};

typedef struct chip {
    uint8_t reg[2][REGISTERS]; /* [0][IOCON] is the one there is */
    uint8_t before[2];         /* what a change is compared with */
    uint8_t at;
    bool addressed;
} chip;

/* The last pin of each port only drives: what is read there is what was written. */
static uint8_t inputs(nh_part *p, const chip *c, int port) {
    uint8_t bits = c->reg[port][OLAT] & 0x80;
    for (int i = 0; i < 7; i++)
        bits |= (uint8_t)(nh_level(p, pins[port][i]) << i);
    return bits;
}

static void show(nh_part *p, const chip *c) {
    for (int port = 0; port < 2; port++) {
        const uint8_t *r = c->reg[port];
        for (int i = 0; i < 8; i++) {
            bool input = r[IODIR] >> i & 1;
            nh_drive(p, pins[port][i], input ? NH_Z : r[OLAT] >> i & 1 ? NH_HIGH : NH_LOW);
            if (i < 7)
                nh_pull(p, pins[port][i], input && r[GPPU] >> i & 1 ? NH_HIGH : NH_Z);
        }
        uint8_t how = c->reg[0][IOCON];
        bool tells = r[INTF] || (how & MIRROR && c->reg[!port][INTF]);
        nh_out out = how & OPEN_DRAIN ? (tells ? NH_LOW : NH_Z) : tells == !!(how & INT_HIGH) ? NH_HIGH : NH_LOW;
        nh_drive(p, ints[port], out);
    }
}

/* The first reason for an interrupt catches the port, and those after it wait. */
static void compare(nh_part *p, chip *c) {
    for (int port = 0; port < 2; port++) {
        uint8_t *r = c->reg[port], now = inputs(p, c, port);
        uint8_t with = (uint8_t)((r[DEFVAL] & r[INTCON]) | (c->before[port] & ~r[INTCON]));
        uint8_t why = (now ^ with) & r[GPINTEN] & r[IODIR];
        if (r[INTF] || !why)
            continue;
        r[INTF] = why;
        r[INTCAP] = now ^ r[IPOL];
        c->before[port] = now;
    }
    show(p, c);
}

static void reset(nh_part *p, chip *c) {
    memset(c, 0, sizeof *c);
    c->reg[0][IODIR] = c->reg[1][IODIR] = 0xff;
    show(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    if (nh_level(p, PIN_A0) || nh_level(p, PIN_A1) || nh_level(p, PIN_A2))
        nh_fault(p, "an address pin is high: this part is described with the address 0x20, all three low");
    nh_load(p, PIN_VDD, 1e-6); /* the most up to 85 C */
    reset(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    if (pin == PIN_SCL || pin == PIN_SDA)
        return;
    if (pin == PIN_RESET && !high)
        reset(p, state);
    if (nh_level(p, PIN_RESET))
        compare(p, state);
}

/* The register behind an address, -1 if there is none. */
static int find(const chip *c, unsigned address, int *port) {
    bool banks = c->reg[0][IOCON] & BANK;
    unsigned which = banks ? address & 0x0f : address >> 1;
    *port = banks ? address >> 4 & 1 : address & 1;
    if (which >= REGISTERS || (banks && address > 0x1a))
        return -1;
    return (int)which;
}

static uint8_t *cell(chip *c, int port, int which) {
    return &c->reg[which == IOCON ? 0 : port][which];
}

static void advance(chip *c) {
    uint8_t how = c->reg[0][IOCON];
    if (how & NO_SEQUENCE)
        c->at ^= how & BANK ? 0 : 1;
    else
        c->at = c->at >= (how & BANK ? 0x1a : 0x15) ? 0 : c->at + 1;
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port, (void)read;
    c->addressed = false;
    return nh_level(p, PIN_RESET);
}

static bool i2c_write(nh_part *p, void *state, int bus, uint8_t byte) {
    chip *c = state;
    int port, which;
    (void)bus;
    if (!c->addressed) {
        c->at = byte;
        c->addressed = true;
        return true;
    }
    which = find(c, c->at, &port);
    advance(c);
    if (which < 0) {
        nh_note(p, "write to an address without a register");
        return true;
    }
    if (which == INTF || which == INTCAP)
        return true;
    if (which == GPIO)
        which = OLAT;
    if (which == IOCON)
        byte &= (uint8_t)~UNUSED;
    if (which == GPINTEN) {
        /* What is told of from now on is compared with what is there now. */
        uint8_t fresh = byte & ~c->reg[port][GPINTEN];
        c->before[port] = (uint8_t)((c->before[port] & ~fresh) | (inputs(p, c, port) & fresh));
    }
    *cell(c, port, which) = byte;
    compare(p, c);
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int bus) {
    chip *c = state;
    int port, which = find(c, c->at, &port);
    (void)bus;
    advance(c);
    if (which < 0)
        return 0;
    uint8_t value = which == GPIO ? inputs(p, c, port) ^ c->reg[port][IPOL] : *cell(c, port, which);
    if (which == GPIO && c->reg[port][IODIR] & 0x80)
        nh_note(p, "GP%c7 is read as an input, and its maker allows it to be an output only: clear bit 7 of IODIR%c",
                "AB"[port], "AB"[port]);
    if (which == GPIO || which == INTCAP) {
        c->reg[port][INTF] = 0;
        show(p, c); /* the interrupt goes, even if it comes again at once */
        compare(p, c);
    }
    return value;
}

const nh_model mcp23017 = {
    .name = "mcp23017",
    .state_size = sizeof(chip),
    .power = power,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
