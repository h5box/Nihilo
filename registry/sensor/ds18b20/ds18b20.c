/* Maxim DS18B20, after its datasheet 19-7487, Rev 6, with a supply of its own at VDD.
 *
 * It sees nothing but the edges on its wire: it looks at a written bit between 15 and 60 us
 * after the wire fell, and holds a bit that is read for 15 us at least. Not in the sheet, and
 * an estimate: the alarm limits a new one has in its memory (75 and 70 C), that a conversion
 * may be done after 3/4 of its longest time, and byte 6 of its scratchpad.
 * Left out: life from the data wire, which a VDD on ground asks for: it never starts then;
 * noise; how slowly it follows its surroundings; and the memory: what is stored is gone with
 * the supply. */
#include "nh_model.h"

enum { READ_ROM = 0x33, MATCH = 0x55, SEARCH = 0xf0, SEARCH_ALARM = 0xec, SKIP = 0xcc };
enum { CONVERT = 0x44, COPY = 0x48, WRITE = 0x4e, READ = 0xbe, RECALL = 0xb8, HOW_FED = 0xb4 };

typedef enum { DEAF, ROM_COMMAND, MATCHING, SEARCHING, COMMAND, WRITING, SENDING, WORKING } doing;
typedef enum { NOTHING, PRESENT, SILENT, LOOK, HOLD } step;

#define ASLEEP_AMPS 750e-9
#define AWAKE_AMPS 1e-3

typedef struct chip {
    nh_time fell;       /* the wire, the last time */
    nh_time next, done; /* of the wire, and of a conversion or a copy; or NH_NEVER */
    uint64_t rom, bits;
    uint8_t pad[9], stored[3];
    uint8_t out[9];
    uint8_t count, length; /* bits so far, and bits to send */
    uint8_t working;       /* CONVERT or COPY */
    doing doing;
    step step;
    bool low; /* the wire, or what this part does to it */
    bool alarm;
} chip;

static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

static uint8_t checksum(const uint8_t *b, int n) {
    unsigned crc = 0;
    for (int i = 0; i < 8 * n; i++) {
        unsigned bit = (crc ^ b[i / 8] >> i % 8) & 1;
        crc = crc >> 1 ^ (bit ? 0x8c : 0);
    }
    return (uint8_t)crc;
}

static void plan(nh_part *p, chip *c) {
    nh_load(p, PIN_VDD, c->done != NH_NEVER ? AWAKE_AMPS : ASLEEP_AMPS);
    nh_wake_at(p, c->next < c->done ? c->next : c->done);
}

/* ------------------------------------------------------------ what it does */

static int bits_of(const chip *c) {
    return 9 + (c->pad[4] >> 5 & 3);
}

static void convert(nh_part *p, chip *c) {
    double celsius = knob(p, STIM_TEMPERATURE, -55, 125) + 0.5 * knob(p, STIM_DEVIATION, -4, 4);
    double t = celsius * 16;
    int raw = (int)(t < -880 ? -880 : t > 2000 ? 2000 : t < 0 ? t - 0.5 : t + 0.5);
    raw &= ~((1 << (12 - bits_of(c))) - 1);
    c->pad[0] = (uint8_t)raw;
    c->pad[1] = (uint8_t)(raw >> 8);
    int whole = raw >> 4;
    c->alarm = whole >= (int8_t)c->pad[2] || whole <= (int8_t)c->pad[3];
}

static void send(chip *c, const uint8_t *bytes, int n) {
    for (int i = 0; i < n; i++)
        c->out[i] = bytes[i];
    c->doing = SENDING;
    c->count = 0;
    c->length = (uint8_t)(8 * n);
}

static void work(nh_part *p, chip *c, uint8_t command) {
    double slow = knob(p, STIM_SLOWNESS, 0, 1);
    double ms = command == COPY ? 2 + 8 * slow : 750.0 / (1 << (12 - bits_of(c))) * (0.75 + 0.25 * slow);
    c->working = command;
    c->done = nh_now(p) + (nh_time)(ms * NH_MS);
    c->doing = WORKING;
}

static void obey(nh_part *p, chip *c, uint8_t command) {
    static const uint8_t ON_ITS_OWN = 0xff;
    c->doing = DEAF;
    if (c->done != NH_NEVER) {
        nh_note(p, "command 0x%02x comes while it is still working on 0x%02x", command, c->working);
        return;
    }
    switch (command) {
    case CONVERT:
    case COPY:
        work(p, c, command);
        break;
    case WRITE:
        c->doing = WRITING;
        break;
    case READ:
        c->pad[8] = checksum(c->pad, 8);
        send(c, c->pad, 9);
        break;
    case RECALL:
        for (int i = 0; i < 3; i++)
            c->pad[2 + i] = c->stored[i];
        send(c, &ON_ITS_OWN, 1);
        break;
    case HOW_FED:
        send(c, &ON_ITS_OWN, 1);
        break;
    default:
        nh_note(p, "0x%02x is none of its commands", command);
    }
}

static void address(nh_part *p, chip *c, uint8_t command) {
    uint8_t rom[8];
    for (int i = 0; i < 8; i++)
        rom[i] = (uint8_t)(c->rom >> 8 * i);
    c->doing = DEAF;
    switch (command) {
    case READ_ROM:
        send(c, rom, 8);
        break;
    case MATCH:
        c->doing = MATCHING;
        break;
    case SEARCH_ALARM:
        c->doing = c->alarm ? SEARCHING : DEAF;
        break;
    case SEARCH:
        c->doing = SEARCHING;
        break;
    case SKIP:
        c->doing = COMMAND;
        break;
    default:
        nh_note(p, "0x%02x does not say who is meant", command);
    }
}

/* ---------------------------------------------------------------- the wire */

static void expect(chip *c, doing next) {
    c->doing = next;
    c->count = 0;
    c->bits = 0;
}

/* Bit number `count` of what goes on, or -1 if the master writes in this slot. */
static int to_send(const chip *c) {
    bool own = c->rom >> c->count / 3 & 1;
    switch (c->doing) {
    case SENDING:
        return c->count < c->length ? c->out[c->count / 8] >> c->count % 8 & 1 : 1;
    case WORKING:
        return c->done == NH_NEVER;
    case SEARCHING:
        return c->count % 3 == 0 ? own : c->count % 3 == 1 ? !own : -1;
    default:
        return -1;
    }
}

static void take(nh_part *p, chip *c, bool bit) {
    int n = c->count++;
    if (c->doing == SEARCHING) {
        if (bit != (c->rom >> n / 3 & 1))
            c->doing = DEAF;
        else if (n == 3 * 64 - 1)
            expect(c, COMMAND);
        return;
    }
    c->bits |= (uint64_t)bit << n;
    if (c->doing == MATCHING) {
        if (n == 63 && c->bits == c->rom)
            expect(c, COMMAND);
        else if (n == 63)
            c->doing = DEAF;
    } else if (c->doing == WRITING) {
        if (n % 8 == 7)
            c->pad[2 + n / 8] = (uint8_t)(c->bits >> (n - 7));
        if (n == 23) {
            c->pad[4] = (uint8_t)((c->pad[4] & 0x60) | 0x1f);
            c->doing = DEAF;
        }
    } else if (n == 7) {
        uint8_t byte = (uint8_t)c->bits;
        doing was = c->doing;
        c->count = 0;
        c->bits = 0;
        if (was == ROM_COMMAND)
            address(p, c, byte);
        else
            obey(p, c, byte);
    }
}

static void fell(nh_part *p, chip *c) {
    nh_time now = nh_now(p);
    if (c->doing != DEAF && now - c->fell < 60 * NH_US)
        nh_note(p, "a time slot of %.0f us: it needs 60", (double)(now - c->fell) / (double)NH_US);
    c->fell = now;
    if (c->doing == DEAF)
        return;
    int bit = to_send(c);
    double slow = knob(p, STIM_SLOWNESS, 0, 1);
    if (bit == 0)
        nh_drive(p, PIN_DQ, NH_LOW);
    if (bit >= 0 && c->doing != WORKING)
        c->count++;
    if (bit == 1)
        return;
    c->step = bit == 0 ? HOLD : LOOK;
    c->next = now + (nh_time)((15 + 45 * slow) * NH_US);
}

static void rose(nh_part *p, chip *c) {
    double us = (double)(nh_now(p) - c->fell) / (double)NH_US;
    if (us >= 480) {
        expect(c, ROM_COMMAND);
        c->step = PRESENT;
        c->next = nh_now(p) + (nh_time)((15 + 45 * knob(p, STIM_SLOWNESS, 0, 1)) * NH_US);
    } else if (us > 120 && c->doing != DEAF && c->count) { /* not the answer of a neighbour to a reset */
        nh_note(p, "the wire was low for %.0f us: too long for a bit, and a reset needs 480", us);
    } else if (us < 1) {
        nh_note(p, "the wire was low for less than 1 us");
    }
}

/* --------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    static const uint8_t NEW[9] = {0x50, 0x05, 75, 70, 0x7f, 0xff, 0x0c, 0x10, 0};
    chip *c = state;
    if (!on)
        return;
    uint8_t rom[8] = {0x28};
    for (int i = 0; i < 6; i++)
        rom[1 + i] = (uint8_t)((uint64_t)knob(p, STIM_SERIAL, 0, 1e9) >> 8 * i);
    rom[7] = checksum(rom, 7);
    for (int i = 0; i < 8; i++)
        c->rom |= (uint64_t)rom[i] << 8 * i;
    for (int i = 0; i < 9; i++)
        c->pad[i] = NEW[i];
    for (int i = 0; i < 3; i++)
        c->stored[i] = NEW[2 + i];
    c->next = c->done = NH_NEVER;
    c->fell = nh_now(p);
    c->low = !nh_level(p, PIN_DQ);
    plan(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin != PIN_DQ || high == !c->low)
        return;
    c->low = !high;
    if (c->step != PRESENT && c->step != SILENT)
        high ? rose(p, c) : fell(p, c);
    else if (!high)
        c->fell = nh_now(p);
    plan(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    if (c->done <= now) {
        c->done = NH_NEVER;
        if (c->working == CONVERT)
            convert(p, c);
        else
            for (int i = 0; i < 3; i++)
                c->stored[i] = c->pad[2 + i];
    }
    if (c->next <= now) {
        step was = c->step;
        c->next = NH_NEVER;
        c->step = NOTHING;
        if (was == PRESENT) {
            nh_drive(p, PIN_DQ, NH_LOW);
            c->step = SILENT;
            c->next = now + (nh_time)((60 + 180 * knob(p, STIM_SLOWNESS, 0, 1)) * NH_US);
        } else if (was == SILENT || was == HOLD) {
            nh_drive(p, PIN_DQ, NH_Z);
        } else if (was == LOOK) {
            take(p, c, nh_level(p, PIN_DQ));
        }
    }
    plan(p, c);
}

const nh_model ds18b20 = {
    .name = "ds18b20",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
