/* MCP4728, DS22187E. A new address is not written: that takes an edge of LDAC in the middle of a byte. */
#include "channel.h"

enum { CHANNELS = 4 };

typedef struct chip {
    setting in[CHANNELS], out[CHANNELS];
    setting kept[CHANNELS]; /* `internal` upside down, for the factory chooses the internal reference */
    uint8_t bytes[3];
    uint8_t taken, given;
    uint8_t command; /* the first byte of a transfer, and whether there was one */
    bool commanded, done;
    uint8_t at; /* the channel of the next bytes */
    burning burning;
    watch watches[CHANNELS];
    double supply;
} chip;

static const channel OUTS[CHANNELS] = {
    {PIN_VOUTA, ELEM_AMPLIFIERA_VOLTS, ELEM_FLOORA_VOLTS, ELEM_FLOORA_OHMS, ELEM_GROUNDA_OHMS},
    {PIN_VOUTB, ELEM_AMPLIFIERB_VOLTS, ELEM_FLOORB_VOLTS, ELEM_FLOORB_OHMS, ELEM_GROUNDB_OHMS},
    {PIN_VOUTC, ELEM_AMPLIFIERC_VOLTS, ELEM_FLOORC_VOLTS, ELEM_FLOORC_OHMS, ELEM_GROUNDC_OHMS},
    {PIN_VOUTD, ELEM_AMPLIFIERD_VOLTS, ELEM_FLOORD_VOLTS, ELEM_FLOORD_OHMS, ELEM_GROUNDD_OHMS},
};

static setting factory(setting s) {
    s.internal = !s.internal;
    return s;
}

static void refresh(nh_part *p, chip *c) {
    int on = 0;
    bool internal = false;
    for (int i = 0; i < CHANNELS; i++) {
        show(p, &OUTS[i], &c->out[i], c->supply);
        on += !c->out[i].off;
        internal |= c->out[i].internal;
    }
    double amps = on * nh_param(p, PARAM_AWAKE);
    if (!on)
        amps = internal ? nh_param(p, PARAM_REFERENCE) : nh_param(p, PARAM_ASLEEP);
    nh_load(p, PIN_VDD, c->supply > 0 ? amps : 0);
}

static void update(nh_part *p, chip *c) {
    for (int i = 0; i < CHANNELS; i++)
        c->out[i] = c->in[i];
    refresh(p, c);
}

static void reload(nh_part *p, chip *c) {
    for (int i = 0; i < CHANNELS; i++)
        c->in[i] = factory(c->kept[i]);
    update(p, c);
}

static void ready(nh_part *p, chip *c, bool yes) {
    if (yes)
        c->burning.until = 0;
    nh_drive(p, PIN_RDY, yes ? NH_Z : NH_LOW);
}

static void look(nh_part *p, chip *c) {
    double before = c->supply, supply = supply_of(p);
    if (!differs(supply, before))
        return;
    c->supply = supply;
    if (supply == 0 && c->burning.until) {
        nh_note(p, "the supply went during a write of the EEPROM: nobody knows what it holds now");
        c->kept[c->at % CHANNELS].code ^= 0x5a5;
    }
    if (supply == 0 || before == 0) {
        c->burning.told = false;
        ready(p, c, true);
        reload(p, c);
    } else {
        refresh(p, c);
    }
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    look(p, c);
    for (int i = 0; i < CHANNELS; i++)
        observe(p, &OUTS[i], &c->out[i], c->supply, &c->watches[i]);
    if (c->burning.until && nh_now(p) >= c->burning.until)
        ready(p, c, true);
    nh_wake_at(p, nh_now(p) + LOOK);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        wake(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_LDAC && !high && c->supply > 0)
        update(p, c);
}

static bool start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)p, (void)port, (void)read;
    c->taken = c->given = c->at = 0;
    c->commanded = c->done = false;
    return c->supply > 0;
}

/* The channel has new bytes in its input register. `now`: the bit UDAC was low. */
static void latch(nh_part *p, chip *c, int at, bool now) {
    if (!nh_level(p, PIN_LDAC)) {
        update(p, c);
    } else if (now) {
        c->out[at] = c->in[at];
        refresh(p, c);
    }
}

static void store(nh_part *p, chip *c, int first, int last) {
    for (int i = first; i <= last; i++)
        c->kept[i] = factory(c->in[i]);
    burn(p, &c->burning);
    ready(p, c, false);
}

static setting whole(const uint8_t *b) {
    return (setting){
        .code = (uint16_t)((b[0] & 15) << 8 | b[1]),
        .off = b[0] >> 5 & 3,
        .internal = b[0] >> 7,
        .twice = b[0] >> 4 & 1,
    };
}

/* One bit or two for each channel, A first, to the input and the output at once. */
static void choose(nh_part *p, chip *c, uint8_t what, unsigned bits) {
    for (int i = 0; i < CHANNELS; i++) {
        setting *both[2] = {&c->in[i], &c->out[i]};
        for (int k = 0; k < 2; k++) {
            if (what == 4)
                both[k]->internal = bits >> (3 - i) & 1;
            else if (what == 5)
                both[k]->off = bits >> 2 * (3 - i) & 3;
            else
                both[k]->twice = bits >> (3 - i) & 1;
        }
    }
    refresh(p, c);
}

static bool take(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (c->burning.until) {
        if (!c->burning.told)
            nh_note(p, "a command while the EEPROM is written: it is ignored");
        c->burning.told = true;
        return true;
    }
    if (c->done)
        return true;
    bool first = !c->commanded;
    if (first) {
        c->command = byte;
        c->commanded = true;
    }
    uint8_t what = c->command >> 5, how = c->command >> 3 & 3;
    if (what < 2) { /* fast: two bytes for each channel, from A on */
        c->bytes[c->taken++] = byte;
        if (c->taken < 2)
            return true;
        setting *s = &c->in[c->at];
        s->code = (uint16_t)((c->bytes[0] & 15) << 8 | c->bytes[1]);
        s->off = c->bytes[0] >> 4 & 3;
        latch(p, c, c->at, false);
        c->at = (uint8_t)((c->at + 1) % CHANNELS);
        c->taken = 0;
        return true;
    }
    if (what == 2 && how != 1) {
        if (first || (how == 0 && c->taken == 0)) { /* a channel, and UDAC */
            c->at = byte >> 1 & 3;
            c->command = (uint8_t)((c->command & 0xfe) | (byte & 1));
            if (first)
                c->bytes[0] = c->at; /* where a row starts */
            c->taken = 1;
            return true;
        }
        c->bytes[c->taken++] = byte;
        if (c->taken < 3)
            return true;
        c->in[c->at] = whole(&c->bytes[1]);
        latch(p, c, c->at, !(c->command & 1));
        c->taken = how == 0 ? 0 : 1;
        if (how == 3) {
            store(p, c, c->at, c->at);
            c->done = true;
        } else if (how == 2) {
            if (c->at == CHANNELS - 1) {
                store(p, c, c->bytes[0], c->at);
                c->done = true;
            } else {
                c->at++;
            }
        }
        return true;
    }
    if (what == 3) {
        if (first)
            return true;
        nh_note(p, "a new address without the edge of LDAC that it takes: refused");
        c->done = true;
        return false;
    }
    if (what == 4 || what == 6) {
        choose(p, c, what, byte);
        c->done = true;
    } else if (what == 5 && !first) { /* A and B in the first byte, C and D in the second */
        choose(p, c, what, (unsigned)(c->command & 15) << 4 | byte >> 4);
        c->done = true;
    }
    return true;
}

static uint8_t give(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)p, (void)port;
    int at = c->given, channel = at / 6;
    c->given = (uint8_t)((at + 1) % (6 * CHANNELS));
    setting s = at % 6 < 3 ? c->in[channel] : factory(c->kept[channel]);
    switch (at % 3) {
    case 0:
        return (uint8_t)((c->burning.until ? 0 : 0x80) | 0x40 | channel << 4);
    case 1:
        return (uint8_t)(s.internal << 7 | s.off << 5 | s.twice << 4 | s.code >> 8);
    default:
        return (uint8_t)s.code;
    }
}

/* To all on the bus: 0x06 is a reset, 0x08 brings the inputs to the outputs, 0x09 wakes up. */
static bool general(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (c->supply == 0)
        return false;
    if (byte == 0x06) {
        reload(p, c);
    } else if (byte == 0x08) {
        update(p, c);
    } else if (byte == 0x09) {
        for (int i = 0; i < CHANNELS; i++)
            c->in[i].off = c->out[i].off = 0;
        refresh(p, c);
    } else {
        return false;
    }
    return true;
}

const nh_model mcp4728 = {
    .name = "mcp4728",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = start,
    .i2c_write = take,
    .i2c_read = give,
    .i2c_general = general,
};
