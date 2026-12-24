/* Melexis MLX90614ESF-BAA after its datasheet 3901090614, revision 13.
 *
 * The object is a grey body before surroundings that are as warm as the sensor: what arrives is
 * e To^4 + (1 - e) Ta^4, from which the sensor works out To with the emissivity in its EEPROM.
 * That is the usual law of radiation; the sheet only says that the case has to be isothermal.
 *
 * The EEPROM keeps what is written as long as there is a supply, and it counts after sleep: a model
 * starts afresh whenever the power comes. The real one keeps it for ten years.
 *
 * Left out: noise, the outputs of pulses and of the switch, the filters and the second zone that
 * other settings bring, the field of view, a case that is not equally warm everywhere, and that
 * talking to it without a pause disturbs it. What the sheet does not say, and is an estimate: what
 * it answers before the first result (0), and that a cell of the EEPROM that was not erased keeps
 * what it had. */
#include "nh_model.h"

#include <math.h>

#define FIRST (250 * NH_MS)
#define SETTLES (100 * NH_MS) /* with the filters as delivered */
#define EEPROM (5 * NH_MS)
#define WAKES (33 * NH_MS)
#define ON_AMPS 1.3e-3
#define PROGRAMS_AMPS 1.5e-3
#define SLEEP_AMPS 2.5e-6

enum { EMISSIVITY = 4, SMBUS_ADDRESS = 14 };
enum { FROM_EEPROM = 0x20, FLAGS = 0xf0, SLEEP = 0xff };
enum { BUSY = 0x80, RUNNING = 0x10 };

typedef struct chip {
    nh_time result, eeprom, low; /* the next result, the end of a write, since when SDA is low */
    uint16_t ee[32];
    uint16_t own, object, epsilon; /* `epsilon` as it was when the power came */
    uint8_t in[4], out[3];
    uint8_t came, sent;
    bool delivered, running, asleep;
} chip;

static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}

/* CRC-8 with x^8 + x^2 + x + 1. */
static uint8_t pec(uint8_t crc, uint8_t byte) {
    crc ^= byte;
    for (int i = 0; i < 8; i++)
        crc = (uint8_t)(crc & 0x80 ? crc << 1 ^ 7 : crc << 1);
    return crc;
}

/* Figure 22. */
static double accuracy(double own, double object) {
    static const double OWN[] = {-20, 0, 50, 100}, OBJECT[] = {-40, 0, 60, 120, 180, 240};
    static const double KELVIN[7][5] = {{3, 3, 2, 3, 4}, {3, 1, 1, 2, 3}, {2, 1, 0.5, 1, 2}, {3, 2, 1, 1, 2},
                                        {4, 3, 2, 2, 2}, {4, 4, 3, 3, 3}, {4, 4, 4, 4, 4}};
    int x = 0, y = 0;
    while (x < 4 && own > OWN[x])
        x++;
    while (y < 6 && object > OBJECT[y])
        y++;
    return KELVIN[y][x];
}

static uint16_t kelvin(double celsius) {
    return (uint16_t)floor((celsius + 273.15) * 50 + 0.5);
}

static void measure(nh_part *p, chip *c) {
    double own = knob(p, STIM_TEMPERATURE, -40, 125), e = knob(p, STIM_EMISSIVITY, 0, 1);
    double a = pow(own + 273.15, 4), o = pow(knob(p, STIM_SURFACE, -273, 2000) + 273.15, 4);
    double set = c->epsilon / 65535.0, seen = a;
    if (set > 0)
        seen = a + e * (o - a) / set;
    double object = seen > 0 ? pow(seen, 0.25) - 273.15 : -273.15;
    object += accuracy(own, object) * knob(p, STIM_DEVIATION, -1, 1);
    c->own = kelvin(own);
    c->object = object < 382.19 ? (object > -70.01 ? kelvin(object) : 0x27ad) : 0x7fff;
}

static void update(nh_part *p, chip *c) {
    nh_load(p, PIN_VDD, c->asleep ? SLEEP_AMPS : c->eeprom ? PROGRAMS_AMPS : ON_AMPS);
    nh_wake_at(p, c->eeprom && c->eeprom < c->result ? c->eeprom : c->result);
}

static void start(nh_part *p, chip *c) {
    c->own = c->object = 0;
    c->running = c->asleep = false;
    c->eeprom = 0;
    c->epsilon = c->ee[EMISSIVITY];
    c->result = nh_now(p) + FIRST;
    update(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    if (!c->delivered) {
        c->delivered = true;
        c->ee[EMISSIVITY] = 0xffff;
        c->ee[SMBUS_ADDRESS] = 0x005a;
    }
    c->low = NH_NEVER;
    start(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    if (c->eeprom && now >= c->eeprom)
        c->eeprom = 0;
    if (now >= c->result) {
        measure(p, c);
        c->running = true;
        c->result = now + SETTLES;
    }
    update(p, c);
}

/* What wakes it: SDA low for 33 ms while SCL is high. */
static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (!c->asleep)
        return;
    if (pin == PIN_SDA && high && c->low != NH_NEVER && nh_now(p) - c->low > WAKES) {
        start(p, c);
        return;
    }
    c->low = nh_level(p, PIN_SCL) && !nh_level(p, PIN_SDA) ? nh_now(p) : NH_NEVER;
}

static uint16_t word(const chip *c, uint8_t command) {
    unsigned at = command & 0x1f;
    if (command == FLAGS)
        return (uint16_t)((c->eeprom ? BUSY : 0) | (c->running ? RUNNING : 0));
    if (command & FROM_EEPROM)
        return c->ee[at];
    /* One zone: there is no second object. */
    return at == 6 ? c->own : at == 7 ? c->object : 0;
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)p, (void)port;
    if (c->asleep)
        return false;
    if (!read) {
        c->came = 0;
        return true;
    }
    uint16_t v = word(c, c->in[0]);
    uint8_t crc = pec(0, 0xb4);
    c->out[0] = (uint8_t)v;
    c->out[1] = (uint8_t)(v >> 8);
    crc = pec(pec(crc, c->in[0]), 0xb5);
    c->out[2] = pec(pec(crc, c->out[0]), c->out[1]);
    c->sent = 0;
    return true;
}

static void write_cell(nh_part *p, chip *c, unsigned at, uint16_t v) {
    if (c->eeprom) {
        nh_fault(p, "the EEPROM is written while the last write goes on: that takes 5 ms");
        return;
    }
    if (at > 5 && at != 14 && at != 15 && at != 25) {
        nh_note(p, "cell 0x%02x of the EEPROM cannot be written", at);
        return;
    }
    if (at == 5 || at == 15 || at == 25)
        nh_note(p, "cell 0x%02x of the EEPROM holds what the maker has calibrated", at);
    if (at == 2)
        nh_note(p, "what PWMCTRL turns on is left out in this model");
    if (v && c->ee[at])
        nh_fault(p, "cell 0x%02x of the EEPROM is written without having been erased with 0", at);
    else
        c->ee[at] = v;
    c->eeprom = nh_now(p) + EEPROM;
    update(p, c);
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (c->came >= 4)
        return false;
    c->in[c->came++] = byte;
    uint8_t command = c->in[0], crc = pec(0, 0xb4);
    if (c->came == 1) {
        if (command >= 0x40 && command != FLAGS && command != SLEEP) {
            nh_note(p, "0x%02x is no command", command);
            return false;
        }
        return true;
    }
    for (int i = 0; i + 1 < c->came; i++)
        crc = pec(crc, c->in[i]);
    if (command == SLEEP) {
        c->came = 4;
        if (byte != crc)
            return false;
        c->asleep = true;
        c->result = NH_NEVER;
        c->eeprom = 0;
        update(p, c);
        return true;
    }
    if (!(command & FROM_EEPROM) || command == FLAGS) {
        nh_note(p, "0x%02x can only be read", command);
        return false;
    }
    if (c->came < 4)
        return true;
    if (byte != crc) {
        nh_note(p, "a write with a wrong checksum: 0x%02x instead of 0x%02x", byte, crc);
        return false;
    }
    write_cell(p, c, command & 0x1f, (uint16_t)(c->in[1] | c->in[2] << 8));
    return true;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)p, (void)port;
    return c->sent < 3 ? c->out[c->sent++] : 0xff;
}

const nh_model mlx90614 = {
    .name = "mlx90614",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
};
