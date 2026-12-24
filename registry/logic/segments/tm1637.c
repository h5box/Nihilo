/* Titan Micro TM1637, after its datasheet V2.6.
 *
 * The bytes come as on I2C, with START, STOP and an acknowledge, but without an address and with the lowest
 * bit first. The document gives neither the time of a digit nor that of a look at the keys: DIGIT_TIME is an
 * estimate. It says of the display memory after power-up nothing: here it holds a pattern, so that whoever
 * does not write it sees that. Of several keys the first counts, as only one is allowed. */
#include "nh_model.h"
#include <string.h>

#define DIGIT_TIME (500 * NH_US)
#define KEY_TIME (DIGIT_TIME / 8)
#define SINK 30e-3
#define RUNNING 5e-3                 /* most, without LEDs; no typical one is given */
enum { DATA = 1, CONTROL, ADDRESS }; /* the upper two bits of a command */
enum { GRIDS = 6, NO_KEY = 0xff };
enum { READS = 2, FIXED = 4 };

static const int amps[8] = {ELEM_SEG1_AMPS, ELEM_SEG2_AMPS, ELEM_SEG3_AMPS, ELEM_SEG4_AMPS,
                            ELEM_SEG5_AMPS, ELEM_SEG6_AMPS, ELEM_SEG7_AMPS, ELEM_SEG8_AMPS};
static const int grids[GRIDS] = {ELEM_GRID1_CLOSED, ELEM_GRID2_CLOSED, ELEM_GRID3_CLOSED,
                                 ELEM_GRID4_CLOSED, ELEM_GRID5_CLOSED, ELEM_GRID6_CLOSED};

typedef struct chip {
    uint8_t ram[GRIDS];
    uint8_t mode, at, control, key, found;
    /* The wires. */
    bool active, command, writes, reads;
    uint8_t shift, bits;
    /* The scan: 0 to 5 a digit, 6 the keys. */
    uint8_t slot, step;
    bool lit;
    nh_time begins;
} chip;

static void sinks(nh_part *p, uint8_t what) {
    for (int i = 0; i < 8; i++)
        nh_tune(p, amps[i], what >> i & 1 ? SINK : 0);
}

static void digit(nh_part *p, const chip *c, bool on) {
    for (int i = 0; i < GRIDS; i++)
        nh_tune(p, grids[i], on && i == c->slot);
    sinks(p, on ? c->ram[c->slot] : 0);
}

static void begin(nh_part *p, chip *c) {
    static const uint8_t share[8] = {1, 2, 4, 10, 11, 12, 13, 14};
    c->begins = nh_now(p);
    c->step = 0;
    if (c->slot == GRIDS) {
        c->found = NO_KEY;
        sinks(p, 1);
        nh_wake_at(p, c->begins + KEY_TIME);
        return;
    }
    c->lit = c->control & 8;
    if (c->lit)
        digit(p, c, true);
    nh_wake_at(p, c->begins + (c->lit ? DIGIT_TIME * share[c->control & 7] / 16 : DIGIT_TIME));
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    for (int i = 0; i < GRIDS; i++)
        c->ram[i] = i & 1 ? 0xaa : 0x55;
    c->key = NO_KEY;
    nh_load(p, PIN_VDD, RUNNING);
    begin(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->slot < GRIDS && c->lit) {
        c->lit = false;
        digit(p, c, false);
        nh_wake_at(p, c->begins + DIGIT_TIME);
        return;
    }
    if (c->slot == GRIDS) {
        int k = !nh_level(p, PIN_K1) ? 0x10 : !nh_level(p, PIN_K2) ? 0x08 : 0;
        if (k && c->found == NO_KEY)
            c->found = (uint8_t)(0xe0 | k | (7 - c->step));
        if (++c->step < 8) {
            sinks(p, (uint8_t)(1 << c->step));
            nh_wake_at(p, c->begins + KEY_TIME * (c->step + 1u));
            return;
        }
        sinks(p, 0);
        c->key = c->found;
    }
    c->slot = c->slot == GRIDS ? 0 : (uint8_t)(c->slot + 1);
    begin(p, c);
}

static void take(nh_part *p, chip *c) {
    uint8_t in = c->shift;
    if (!c->command) {
        if (c->writes && c->at < GRIDS) {
            c->ram[c->at] = in;
            if (!(c->mode & FIXED))
                c->at++;
        }
        return;
    }
    c->command = false;
    c->writes = in >> 6 == ADDRESS;
    if (in >> 6 == DATA) {
        c->mode = in & 0x0f;
        if (in & 9)
            nh_fault(p, "command %02x: the lowest bit and bit 3 have to be 0, for they are for the maker's tests", in);
        c->reads = c->mode & READS;
        if (c->reads)
            c->shift = c->key;
    } else if (in >> 6 == CONTROL) {
        c->control = in & 0x0f;
    } else if (in >> 6 == ADDRESS) {
        c->at = in & 0x0f;
    } else {
        nh_fault(p, "%02x is no command", in);
    }
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_DIO && nh_level(p, PIN_CLK)) {
        c->active = !high;
        c->command = !high;
        c->writes = c->reads = false;
        c->bits = 0;
        return;
    }
    if (pin != PIN_CLK || !c->active)
        return;
    if (high) {
        if (c->bits < 8 && !(c->reads && !c->command))
            c->shift = (uint8_t)(c->shift >> 1 | (nh_level(p, PIN_DIO) ? 0x80 : 0));
        c->bits++;
        return;
    }
    if (c->bits == 8) {
        nh_drive(p, PIN_DIO, NH_LOW); /* the acknowledge */
        if (c->reads)
            c->shift = NO_KEY; /* one byte; what a second one is no document says */
        else
            take(p, c);
        return;
    }
    if (c->bits == 9)
        c->bits = 0;
    bool low = c->reads && !(c->shift >> c->bits & 1);
    nh_drive(p, PIN_DIO, low ? NH_LOW : NH_Z);
}

const nh_model tm1637 = {
    .name = "tm1637",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
