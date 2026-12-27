/* TI BQ34Z100-R2, after its technical reference manual SLUUCO5A. Its flash as it leaves the
 * factory stands in flash.csv: the parameters that do something here, or that a driver may ask
 * for. It keeps what is written into it when the supply goes, and forgets it with the scenario.
 *
 * On `Flash Update OK Cell Volt` the documents disagree. The manual forbids writing the flash below
 * it, 2.8 V, without exception. But with an outer divider a new gauge reads about 0.8 V, as it
 * still counts on the inner one, and yet the datasheet has it set up in that state. What the chip
 * does then is not known: here it takes the first setup, and keeps to the limit once the outer
 * divider is in use, for which the datasheet says how it is reckoned. */
#include "nh_math.h"
#include "nh_model.h"

/* Bytes that go out at 0x00 to 0x7f. */
enum {
    CONTROL = 0x00,
    SOC = 0x02,
    MAX_ERROR = 0x03,
    REMAINING = 0x04,
    FULL = 0x06,
    VOLTAGE = 0x08,
    AVERAGE_CURRENT = 0x0a,
    TEMPERATURE = 0x0c,
    FLAGS = 0x0e,
    CURRENT = 0x10,
    TIME_TO_EMPTY = 0x18,
    TIME_TO_FULL = 0x1a,
    PASSED_CHARGE = 0x1c,
    SCALES = 0x20,
    ENERGY = 0x24,
    POWER = 0x26,
    SERIAL_NUMBER = 0x28,
    INNER_TEMPERATURE = 0x2a,
    CYCLES = 0x2c,
    HEALTH = 0x2e,
    CHARGE_VOLTAGE = 0x30,
    CHARGE_CURRENT = 0x32,
    PACK_CONFIGURATION = 0x3a,
    DESIGN_CAPACITY = 0x3c,
    FLASH_CLASS = 0x3e,
    FLASH_BLOCK = 0x3f,
    BLOCK = 0x40,
    CHECKSUM = 0x60,
    BLOCK_CONTROL = 0x61,
    TRUE_REMAINING = 0x68,
    TRUE_FULL = 0x6a,
};
/* Of CONTROL_STATUS, FLAGS and the pack configuration. */
enum { SEALED = 0x2000, NOT_FULL_ACCESS = 0x4000 };
enum { FULLY_CHARGED = 0x0200, MAY_CHARGE = 0x0100, AT_REST = 0x0080, LOW = 0x0004, EMPTY = 0x0002, DISCHARGING = 1 };
enum { OUTER_DIVIDER = 0x0800, FULL_IS_REMAINING = 0x0010, THERMISTOR = 0x0001 };

#define TICK (125 * NH_MS)
#define TICKS 8 /* a second, after which the commands show something new */
#define WAKE_TIME (250 * NH_MS)
#define BUS_FREE (66 * NH_US)
#define REST_SECONDS 360
#define PULL_DOWN 5e3
#define RUN_AMPS 145e-6
/* CC Gain is 4.768 over the milliohms of the shunt. */
#define GAIN 4.768

typedef struct place {
    const char *name;
    unsigned subclass, offset, bytes, value;
} place;

/* The first line of the table becomes a place without bytes. */
#define name ""
#define subclass 0
#define offset 0
#define bytes 0
#define value 0
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wmissing-braces"
static const place PLACES[] = {
#include "flash.csv"
};
#pragma GCC diagnostic pop
#undef name
#undef subclass
#undef offset
#undef bytes
#undef value

enum { CHARGING = 36, DATA = 48, THRESHOLDS = 49, REGISTERS = 64, POWERING = 68, CURRENTS = 81, STATE = 82 };
enum { CALIBRATION = 104, DEADBAND = 107 };
static const uint8_t SUBCLASSES[] = {CHARGING, DATA,  THRESHOLDS,  REGISTERS, POWERING,
                                     CURRENTS, STATE, CALIBRATION, DEADBAND};
#define KNOWN (sizeof SUBCLASSES)

typedef struct flash {
    uint8_t at[KNOWN][64];
} flash;

typedef struct chip {
    bool programmed;
    bool sealed, closed; /* the second: as it will be after a reset */
    flash stored, used;  /* the second as of the last reset */
    uint8_t ram[128];
    uint8_t pointer;
    bool pointing;
    uint16_t before; /* the last word to CONTROL */
    nh_time awake, freed;
    uint8_t ticks;
    double millivolts, milliamps; /* sums over the ticks */
    double average;               /* mA */
    bool settled;
    double remaining, passed, cycle; /* mAh */
    uint32_t rest;                   /* seconds */
    double window;                   /* mAh in this window of the taper */
    uint32_t window_seconds, windows;
    bool ended, full, low, empty;
} chip;

/* --------------------------------------------------------------------- flash */

static uint8_t *cell(flash *f, unsigned subclass, unsigned offset) {
    for (unsigned i = 0; i < KNOWN; i++)
        if (SUBCLASSES[i] == subclass && offset < sizeof f->at[i])
            return &f->at[i][offset];
    return NULL;
}

static void store(flash *f, unsigned subclass, unsigned offset, unsigned bytes, uint32_t value) {
    for (unsigned i = bytes; i--; value >>= 8)
        *cell(f, subclass, offset + i) = (uint8_t)value;
}

static uint32_t fetch(flash *f, unsigned subclass, unsigned offset, unsigned bytes) {
    uint32_t value = 0;
    for (unsigned i = 0; i < bytes; i++)
        value = value << 8 | *cell(f, subclass, offset + i);
    return value;
}
static unsigned number(chip *c, unsigned subclass, unsigned offset) {
    return fetch(&c->used, subclass, offset, 2);
}
static unsigned byte_of(chip *c, unsigned subclass, unsigned offset) {
    return fetch(&c->used, subclass, offset, 1);
}

/* Its own format: 128 more than the exponent, the sign, and what follows the first one. */
static double real(chip *c, unsigned subclass, unsigned offset) {
    uint32_t v = fetch(&c->used, subclass, offset, 4);
    double mantissa = ((v & 0x7fffff) | 0x800000) / 16777216.0;
    for (int e = (int)(v >> 24) - 128; e; e += e < 0 ? 1 : -1)
        mantissa *= e < 0 ? 0.5 : 2;
    return v & 0x800000 ? -mantissa : mantissa;
}

/* ------------------------------------------------------------------- results */

static void put(chip *c, unsigned at, double number) {
    int64_t v = (int64_t)(number + (number < 0 ? -0.5 : 0.5));
    v = v > 65535 ? 65535 : v < -32768 ? -32768 : v;
    c->ram[at] = (uint8_t)v;
    c->ram[at + 1] = (uint8_t)(v >> 8);
}

/* Charge of a lithium-cobalt cell at rest, 0 to 1. An estimate, see package.nhl. */
static double charge_at(double millivolts) {
    static const uint16_t CURVE[] = {3000, 3600, 3690, 3740, 3780, 3830, 3900, 3980, 4060, 4140, 4200};
    if (millivolts <= CURVE[0])
        return 0;
    for (int i = 1; i <= 10; i++)
        if (millivolts < CURVE[i])
            return (i - 1 + (millivolts - CURVE[i - 1]) / (CURVE[i] - CURVE[i - 1])) / 10;
    return 1;
}

static bool outside(chip *c) {
    return fetch(&c->used, REGISTERS, 0, 2) & OUTER_DIVIDER;
}
static double cells(chip *c) {
    unsigned n = byte_of(c, REGISTERS, 7);
    return n ? n : 1;
}

/* Temperature in 0.1 K. */
static double temperature(nh_part *p, chip *c) {
    double kelvin = nh_ambient(p) + 273.15;
    if (fetch(&c->used, REGISTERS, 0, 2) & THERMISTOR) {
        /* Semitec 103AT from REG25 to TS: 10 kohm at 25 C, B 3435 K. */
        double at = nh_volts(p, PIN_P6_TS), ohms = PULL_DOWN * (nh_volts(p, PIN_REG25) / (at > 1e-3 ? at : 1e-3) - 1);
        kelvin = 1 / (1 / 298.15 + nh_log(ohms > 1 ? ohms / 10e3 : 1e-4) / 3435);
    }
    /* 25 C are 2981.5: the last digits of the circuit's solution shall not decide which way that is rounded.
     * It is good to 0.1 mV at best, which are 3 mK. */
    return kelvin * 10 + 0.03;
}

/* Section 3.7, by a current that has become small. */
static void look_for_end(chip *c, double millivolts, double milliamps) {
    unsigned length = byte_of(c, CHARGING, 6);
    double least = number(c, CHARGING, 2) / 256.0, scale = byte_of(c, DATA, 60);
    double high = (number(c, DATA, 19) - (double)number(c, CHARGING, 4)) * cells(c) / (scale > 0 ? scale : 1);
    if (milliamps <= 0 || c->average >= number(c, CHARGING, 0) || millivolts <= high) {
        c->window = 0;
        c->window_seconds = c->windows = 0;
        return;
    }
    c->window += milliamps / 3600;
    if (++c->window_seconds < length)
        return;
    c->windows = c->window > least ? c->windows + 1 : 0;
    c->window = 0;
    c->window_seconds = 0;
    if (c->windows < 2 || c->ended)
        return;
    c->ended = true;
    if (fetch(&c->used, REGISTERS, 0, 2) & FULL_IS_REMAINING)
        c->remaining = number(c, STATE, 0);
}

static void count(chip *c, double millivolts, double milliamps) {
    double most = number(c, STATE, 0);
    if (!c->settled) {
        c->remaining = most * charge_at(millivolts / cells(c));
        c->average = milliamps;
        c->settled = true;
    }
    c->average += (milliamps - c->average) / 4;
    c->remaining += milliamps / 3600;
    c->passed += milliamps / 3600;
    bool still = c->average < number(c, CURRENTS, 4) && c->average > -(double)number(c, CURRENTS, 4);
    c->rest = still ? c->rest + 1 : 0;
    if (c->rest == number(c, CURRENTS, 6) + REST_SECONDS)
        c->remaining = most * charge_at(millivolts / cells(c));
    c->remaining = c->remaining < 0 ? 0 : c->remaining > most ? most : c->remaining;
    look_for_end(c, millivolts, milliamps);

    c->cycle -= milliamps < 0 ? milliamps / 3600 : 0;
    if (c->cycle >= number(c, DATA, 8)) {
        c->cycle = 0;
        store(&c->stored, DATA, 6, 2, fetch(&c->stored, DATA, 6, 2) + 1);
    }
}

static bool between(bool was, double value, double set, double clear) {
    return set < clear ? value <= set || (was && value < clear) : value >= set || (was && value > clear);
}

static void show(nh_part *p, chip *c, double millivolts, double milliamps) {
    double most = number(c, STATE, 0), design = number(c, DATA, 11), tenths = temperature(p, c);
    double percent = most > 0 ? 100 * c->remaining / most : 0, celsius = tenths / 10 - 273.15;
    double slack = number(c, CURRENTS, 0);
    c->full = between(c->full, percent, byte_of(c, CHARGING, 9), byte_of(c, CHARGING, 10));
    c->low = between(c->low, c->remaining, number(c, THRESHOLDS, 0), number(c, THRESHOLDS, 2));
    c->empty = between(c->empty, c->remaining, number(c, THRESHOLDS, 4), number(c, THRESHOLDS, 6));
    if (percent < byte_of(c, CHARGING, 8))
        c->ended = false;

    c->ram[SOC] = (uint8_t)(percent + 0.5);
    c->ram[MAX_ERROR] = 100;
    put(c, REMAINING, c->remaining);
    put(c, FULL, most);
    put(c, TRUE_REMAINING, c->remaining);
    put(c, TRUE_FULL, most);
    put(c, VOLTAGE, millivolts);
    put(c, CURRENT, milliamps);
    put(c, AVERAGE_CURRENT, c->average);
    put(c, TEMPERATURE, tenths);
    put(c, INNER_TEMPERATURE, (nh_ambient(p) + 273.15) * 10);
    put(c, FLAGS,
        (c->full ? FULLY_CHARGED : 0) | (c->ended ? 0 : MAY_CHARGE) |
            (c->rest >= number(c, CURRENTS, 6) + REST_SECONDS ? AT_REST : 0) | (c->low ? LOW : 0) |
            (c->empty ? EMPTY : 0) | (c->average < -slack ? DISCHARGING : 0));
    put(c, TIME_TO_EMPTY, c->average < -slack ? c->remaining * -60 / c->average : 65535);
    put(c, TIME_TO_FULL, c->average > number(c, CURRENTS, 2) ? (most - c->remaining) * 60 / c->average : 65535);
    put(c, PASSED_CHARGE, c->passed);
    put(c, ENERGY, c->remaining * number(c, DATA, 0) * cells(c) / 1e4);
    put(c, POWER, millivolts * c->average / 1e4);
    put(c, HEALTH, design > 0 && most < design ? 100 * most / design : 100);
    put(c, CYCLES, fetch(&c->stored, DATA, 6, 2));

    /* The JEITA ranges of temperature. */
    int range = -1;
    for (int i = 0; i < 4; i++)
        range += celsius >= (int8_t)byte_of(c, DATA, 26 + (unsigned)i);
    bool allowed = range >= 0 && range < 3;
    put(c, CHARGE_VOLTAGE, allowed ? number(c, DATA, 17 + 2 * (unsigned)range) * cells(c) : 0);
    put(c, CHARGE_CURRENT, allowed ? design * byte_of(c, DATA, 23 + (unsigned)range) / 100 : 0);
}

static void measure(nh_part *p, chip *c) {
    /* The converter sees 1 V at most. */
    double at = nh_volts(p, PIN_BAT) / (outside(c) ? 1 : 5), gain = real(c, CALIBRATION, 0);
    c->millivolts += (at < 0 ? 0 : at > 1 ? 1 : at) * number(c, CALIBRATION, 14);
    double across = nh_volts(p, PIN_SRP) - nh_volts(p, PIN_SRN) + 10e-6 * nh_stimulus(p, STIM_DEVIATION);
    across = across > 0.125 ? 0.125 : across < -0.125 ? -0.125 : across;
    c->milliamps += across * 1e6 * gain / GAIN;
    if (++c->ticks < TICKS)
        return;
    double millivolts = c->millivolts / TICKS, milliamps = c->milliamps / TICKS, dead = byte_of(c, DEADBAND, 1);
    /* It tells whole millivolts and milliamperes. */
    int32_t v = (int32_t)(millivolts + 0.5), i = (int32_t)(milliamps + (milliamps < 0 ? -0.5 : 0.5));
    millivolts += nh_converted_from(p, PIN_BAT, v, 0, 0xffff) - v;
    milliamps += nh_converted_from(p, PIN_SRP, i, -0x8000, 0x7fff) - i;
    if (milliamps < dead && milliamps > -dead)
        milliamps = 0;
    c->ticks = 0;
    c->millivolts = c->milliamps = 0;
    count(c, millivolts, milliamps);
    show(p, c, millivolts, milliamps);
}

/* ------------------------------------------------------------------ commands */

static void reset(nh_part *p, chip *c) {
    c->used = c->stored;
    for (unsigned i = 0; i < sizeof c->ram; i++)
        c->ram[i] = 0;
    put(c, PACK_CONFIGURATION, number(c, REGISTERS, 0));
    put(c, DESIGN_CAPACITY, number(c, DATA, 11));
    put(c, SERIAL_NUMBER, number(c, DATA, 4));
    for (unsigned i = 0; i < 3; i++)
        c->ram[SCALES + i] = (uint8_t)byte_of(c, DATA, 60 + i);
    c->pointing = c->settled = c->ended = c->full = c->low = c->empty = false;
    c->ticks = 0;
    c->millivolts = c->milliamps = c->average = c->passed = c->window = 0;
    c->rest = c->window_seconds = c->windows = 0;
    c->before = 0;
    c->sealed = c->closed;
    c->awake = nh_now(p) + WAKE_TIME;
    nh_tune(p, ELEM_DIVIDER_CLOSED, !outside(c));
    nh_load(p, PIN_REG25, RUN_AMPS);
    nh_wake_at(p, c->awake + TICK);
}

static uint8_t checksum(const chip *c) {
    unsigned sum = 0;
    for (unsigned i = 0; i < 32; i++)
        sum += c->ram[BLOCK + i];
    return (uint8_t)(255 - sum);
}

/* The block of the flash that was chosen, to 0x40 to 0x5f or from there. */
static void move_block(chip *c, bool in) {
    for (unsigned i = 0; i < 32; i++) {
        uint8_t *at = cell(&c->stored, c->ram[FLASH_CLASS], c->ram[FLASH_BLOCK] * 32u + i);
        if (in && at)
            *at = c->ram[BLOCK + i];
        else if (!in)
            c->ram[BLOCK + i] = at ? *at : 0;
    }
    c->ram[CHECKSUM] = checksum(c);
}

static void write_flash(nh_part *p, chip *c, uint8_t sum) {
    if (sum != checksum(c)) {
        nh_note(p, "the checksum of the block is wrong: nothing is written into the flash");
        return;
    }
    if (outside(c) && nh_volts(p, PIN_BAT) * 5000 < number(c, POWERING, 0)) {
        nh_note(p, "the battery is below `Flash Update OK Cell Volt`: nothing is written into the flash");
        return;
    }
    move_block(c, true);
}

static void obey(nh_part *p, chip *c, uint16_t word) {
    uint16_t answer = 0, before = c->before;
    c->before = word;
    switch (word) {
    case 0x0000:
        answer = c->sealed ? SEALED | NOT_FULL_ACCESS : 0;
        break;
    case 0x0001:
        answer = 0x0100;
        break;
    case 0x0007:
        answer = before;
        break;
    case 0x0020:
        c->sealed = c->closed = true;
        break;
    case 0x3672:
        if (before == 0x0414)
            c->sealed = false;
        break;
    case 0x0041:
        if (!c->sealed)
            reset(p, c);
        return;
    default:
        break;
    }
    put(c, CONTROL, answer);
}

static bool written(nh_part *p, chip *c, uint8_t at, uint8_t byte) {
    bool flash = at == FLASH_CLASS || at == FLASH_BLOCK || (at >= BLOCK && at <= BLOCK_CONTROL);
    if (at > CONTROL + 1 && (!flash || c->sealed))
        return false;
    if (at == CHECKSUM) {
        write_flash(p, c, byte);
        return true;
    }
    c->ram[at] = byte;
    if (at == CONTROL + 1)
        obey(p, c, (uint16_t)(c->ram[CONTROL] | byte << 8));
    if (at == FLASH_CLASS || at == FLASH_BLOCK)
        move_block(c, false);
    return true;
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    if (!c->programmed) {
        c->programmed = true;
        for (unsigned i = 1; i < sizeof PLACES / sizeof PLACES[0]; i++)
            store(&c->stored, PLACES[i].subclass, PLACES[i].offset, PLACES[i].bytes, PLACES[i].value);
    }
    reset(p, c);
}

static void wake(nh_part *p, void *state) {
    measure(p, state);
    nh_wake_at(p, nh_now(p) + TICK);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port, (void)read;
    if (nh_now(p) < c->awake)
        return false;
    if (c->freed && nh_now(p) < c->freed + BUS_FREE)
        nh_fault(p, "a START less than 66 us after a STOP: it asks for that much between two transfers");
    c->freed = 0;
    c->pointing = !read;
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (c->pointing) {
        c->pointing = false;
        c->pointer = byte & 127;
        return byte < 128;
    }
    bool taken = written(p, c, c->pointer, byte);
    c->pointer = (c->pointer + 1) & 127;
    return taken;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)p, (void)port;
    uint8_t byte = c->ram[c->pointer];
    c->pointer = (c->pointer + 1) & 127;
    return byte;
}

static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    ((chip *)state)->freed = nh_now(p);
}

const nh_model bq34z100 = {
    .name = "bq34z100",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
