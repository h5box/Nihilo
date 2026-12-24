/* MCP4725, DS22039D. */
#include "channel.h"

typedef struct chip {
    setting now, kept; /* kept: XOR with what the factory writes, the middle of the scale */
    uint8_t in[3];
    uint8_t taken, given;
    burning burning;
    watch watch;
    double supply;
} chip;

static const channel OUT = {PIN_VOUT, ELEM_AMPLIFIER_VOLTS, ELEM_FLOOR_VOLTS, ELEM_FLOOR_OHMS, ELEM_GROUND_OHMS};
enum { FACTORY = 0x800 };

static void reload(chip *c) {
    c->now = c->kept;
    c->now.code ^= FACTORY;
}

static void refresh(nh_part *p, chip *c) {
    show(p, &OUT, &c->now, c->supply);
    nh_load(p, PIN_VDD, c->supply > 0 ? nh_param(p, c->now.off ? PARAM_ASLEEP : PARAM_AWAKE) : 0);
}

static void look(nh_part *p, chip *c) {
    double supply = supply_of(p);
    if (!differs(supply, c->supply))
        return;
    if (c->supply == 0) {
        reload(c);
        c->burning.told = false;
        if (nh_level(p, PIN_A0))
            nh_fault(p, "A0 is high: it answers at 0x61 then, and this part is described with 0x60");
    }
    if (supply == 0 && c->burning.until) {
        nh_note(p, "the supply went during a write of the EEPROM: nobody knows what it holds now");
        c->kept.code ^= 0x5a5;
        c->burning.until = 0;
    }
    c->supply = supply;
    refresh(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    look(p, c);
    observe(p, &OUT, &c->now, c->supply, &c->watch);
    if (c->burning.until && nh_now(p) >= c->burning.until)
        c->burning.until = 0;
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

static bool start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port, (void)read;
    c->taken = c->given = 0;
    return c->supply > 0 && !nh_level(p, PIN_A0);
}

static void set(nh_part *p, chip *c, uint16_t code, uint8_t off) {
    c->now.code = code;
    c->now.off = off;
    refresh(p, c);
}

static bool take(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    c->in[c->taken++] = byte;
    bool fast = c->in[0] >> 6 == 0;
    if (c->taken < (fast ? 2 : 3))
        return true;
    c->taken = 0;
    uint8_t what = c->in[0] >> 5;
    if (c->burning.until) {
        if (!c->burning.told)
            nh_note(p, "a command while the EEPROM is written: it is ignored");
        c->burning.told = true;
    } else if (fast) {
        set(p, c, (uint16_t)((c->in[0] & 15) << 8 | c->in[1]), c->in[0] >> 4 & 3);
    } else if (what == 2 || what == 3) {
        set(p, c, (uint16_t)(c->in[1] << 4 | c->in[2] >> 4), c->in[0] >> 1 & 3);
        if (what == 3) {
            c->kept = c->now;
            c->kept.code ^= FACTORY;
            burn(p, &c->burning);
        }
    }
    return true;
}

static uint8_t give(nh_part *p, void *state, int port) {
    chip *c = state;
    uint16_t kept = c->kept.code ^ FACTORY;
    (void)port, (void)p;
    int at = c->given;
    c->given = (uint8_t)((at + 1) % 5);
    switch (at) {
    case 0:
        return (uint8_t)((c->burning.until ? 0 : 0x80) | 0x40 | c->now.off << 1);
    case 1:
        return (uint8_t)(c->now.code >> 4);
    case 2:
        return (uint8_t)(c->now.code << 4);
    case 3:
        return (uint8_t)(c->kept.off << 5 | kept >> 8);
    default:
        return (uint8_t)kept;
    }
}

/* To all on the bus: 0x06 is a reset, 0x09 wakes up. */
static bool general(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (c->supply == 0 || (byte != 0x06 && byte != 0x09))
        return false;
    if (byte == 0x06)
        reload(c);
    else
        c->now.off = 0;
    refresh(p, c);
    return true;
}

const nh_model mcp4725 = {
    .name = "mcp4725",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = start,
    .i2c_write = take,
    .i2c_read = give,
    .i2c_general = general,
};
