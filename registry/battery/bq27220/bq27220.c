/* TI BQ27220, after its technical reference manual SLUUBD4A. Its data memory as it comes up stands in
 * memory.csv: the parameters that do something here, or that a driver may ask for. It is lost with
 * the supply; nobody has programmed its OTP. `Design Energy` is not in the manual's table: it is what the
 * checksum of the manual's example in chapter 6 leaves for these two bytes.
 *
 * Where the manual is silent: the charge at the start is that of the curve in the data memory, as a part
 * of the full one, and a cycle that learns ends with EDV2. */
#include "nh_model.h"

/* Bytes that go out at 0x00 to 0x7f. */
enum {
    CONTROL = 0x00,
    AT_RATE = 0x02,
    AT_RATE_TIME = 0x04,
    TEMPERATURE = 0x06,
    VOLTAGE = 0x08,
    BATTERY_STATUS = 0x0a,
    CURRENT = 0x0c,
    REMAINING = 0x10,
    FULL = 0x12,
    AVERAGE_CURRENT = 0x14,
    TIME_TO_EMPTY = 0x16,
    TIME_TO_FULL = 0x18,
    PASSED_CHARGE = 0x22,
    POWER = 0x24,
    INNER_TEMPERATURE = 0x28,
    CYCLES = 0x2a,
    SOC = 0x2c,
    HEALTH = 0x2e,
    CHARGE_VOLTAGE = 0x30,
    CHARGE_CURRENT = 0x32,
    TRIP_DISCHARGE = 0x34,
    TRIP_CHARGE = 0x36,
    OPERATION_STATUS = 0x3a,
    DESIGN_CAPACITY = 0x3c,
    COMMAND = 0x3e,
    BLOCK = 0x40,
    CHECKSUM = 0x60,
    LENGTH = 0x61,
};

/* Data memory. */
enum {
    MEMORY = 0x9180,
    MEMORY_END = 0x92e0,
    DEADBAND = 0x91de,
    INHIBIT_LOW = 0x91f5,
    INHIBIT_HIGH = 0x91f7,
    INHIBIT_SLACK = 0x91f9,
    CHARGING_CURRENT = 0x91fb,
    CHARGING_VOLTAGE = 0x91fd,
    TAPER_CURRENT = 0x9201,
    CONFIG_A = 0x9206,
    CONFIG_B = 0x9208,
    SOC_DELTA = 0x920b,
    IO_CONFIG = 0x920d,
    INIT_DISCHARGE = 0x920e,
    INIT_CHARGE = 0x9210,
    DEVICE_TYPE = 0x9212,
    SLEEP_CURRENT = 0x9217,
    SLEEP_TIME = 0x921f,
    DISCHARGE_CURRENT = 0x9228,
    CHARGE_CURRENT_FROM = 0x922a,
    QUIT_CURRENT = 0x922c,
    HOT_CHARGE = 0x9232,
    HOT_DISCHARGE = 0x9237,
    DOWN_VOLTAGE = 0x9240,
    DOWN_TIME = 0x9242,
    UP_VOLTAGE = 0x9243,
    BATTERY_LOW = 0x9251,
    LEARNING_LOW = 0x925b,
    OVERLOAD = 0x9264,
    SELF_DISCHARGE = 0x9268,
    NEAR_FULL = 0x926b,
    CYCLE_PERCENT = 0x927d,
    FLAGS_A = 0x927f,
    FLAGS_B = 0x9281,
    FD = 0x9282,
    FC = 0x9288,
    TD = 0x928e,
    TC = 0x9294,
    GAUGING = 0x929b,
    FULL_CAPACITY = 0x929d,
    DESIGN = 0x929f,
    TAPER_VOLTAGE = 0x92a5,
    EDV0 = 0x92b4, /* the voltage, then the seconds; EDV1 and EDV2 behind it */
    CURVE = 0x92bd,
};
/* Of the configurations. */
enum { SENSE_BATTERY = 0x0080, MAY_SLEEP = 0x0400, THERMISTOR = 0x8000, SEAL = 0x0800 };
enum { ON_REMOVAL = 0x80, ON_LOW = 0x40, ON_CHANGE = 0x20, ON_HOT = 0x04, HIGH_IS_ACTIVE = 0x02 };
enum { LIMITED = 0x0100, COMPENSATED = 0x0008, FULL_IS_REMAINING = 0x0002, OF_FULL = 0x0001 };
/* Of BatteryStatus and OperationStatus. */
enum {
    DISCHARGED = 0x8000,
    RESTING_SEEN = 0x4000,
    SLEEPS = 0x1000,
    TOO_HOT_CHARGE = 0x0800,
    TOO_HOT_DISCHARGE = 0x0400,
    CHARGED = 0x0200,
    INHIBITED = 0x0100,
    STOP_CHARGE = 0x0040,
    RESTING_GOOD = 0x0020,
    PRESENT = 0x0008,
    STOP_DISCHARGE = 0x0004,
    DOWN = 0x0002,
    DISCHARGING = 0x0001,
};
enum { UPDATING = 0x0400, TRIPPED = 0x80, STARTED = 0x20, LEARNS = 0x10, BELOW_EDV2 = 0x08, CALIBRATES = 0x01 };

#define TICK (125 * NH_MS)
#define TICKS 8 /* a second, after which the commands show something new */
#define WAKE_TIME (250 * NH_MS)
#define BUS_FREE (66 * NH_US)
#define PULSE NH_MS
#define SHUNT 10e-3
#define RUN_AMPS 50e-6
#define SLEEP_AMPS 9e-6
#define WAKE_MILLIAMPS 30
#define SLEEP_SECONDS 20
#define TAPER_SECONDS 40
#define TAPER_LEAST 0.25   /* mAh */
#define CHARGE_AGAIN 10    /* mAh that end a cycle that learns */
#define UPDATE_SECONDS 240 /* after which it leaves the update by itself */

typedef struct place {
    const char *name;
    unsigned address, bytes, value;
} place;

/* The first line of the table becomes a place without bytes. */
#define name ""
#define address 0
#define bytes 0
#define value 0
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wmissing-braces"
static const place PLACES[] = {
#include "memory.csv"
};
#pragma GCC diagnostic pop
#undef name
#undef address
#undef bytes
#undef value

typedef enum access { FULL_ACCESS = 1, UNSEALED = 2, SEALED = 3 } access;

typedef struct chip {
    uint8_t memory[MEMORY_END - MEMORY];
    uint8_t ram[128];
    uint8_t pointer;
    bool pointing;
    access access;
    uint16_t before;  /* the last word to CONTROL */
    bool answered;    /* CONTROL reads 0xffa5 once */
    unsigned entered; /* what is asked: an update, or one of the ways out of it */
    bool updating;
    unsigned update_seconds;
    nh_time awake, freed, next, pulse_ends;
    uint8_t ticks;
    double millivolts, milliamps; /* sums over the ticks */
    double average;               /* mA */
    bool present, told_present, settled, asleep;
    double full, remaining, passed, cycle; /* mAh */
    unsigned cycles;
    bool learns;
    double drawn, charged; /* mAh in the cycle that learns */
    unsigned below;        /* how many of the EDV have been passed: 0 none, 1 EDV2, 3 EDV0 */
    unsigned low_seconds, still_seconds, down_seconds, hot_seconds, skipped;
    double window; /* mAh in this window of the taper */
    unsigned window_seconds, windows;
    unsigned status;
    int percent;
    bool tripped;
    bool calibrates;
} chip;

/* -------------------------------------------------------------- data memory */

static unsigned number(const chip *c, unsigned at, unsigned n) {
    unsigned v = 0;
    for (unsigned i = 0; i < n; i++)
        v = v << 8 | c->memory[at - MEMORY + i];
    return v;
}
static unsigned word(const chip *c, unsigned at) {
    return number(c, at, 2);
}
static unsigned byte_of(const chip *c, unsigned at) {
    return number(c, at, 1);
}
static double celsius_of(const chip *c, unsigned at) {
    return (int16_t)word(c, at) / 10.0;
}

static void load_defaults(chip *c) {
    for (unsigned i = 0; i < sizeof c->memory; i++)
        c->memory[i] = 0;
    for (unsigned i = 1; i < sizeof PLACES / sizeof PLACES[0]; i++)
        for (unsigned k = 0; k < PLACES[i].bytes; k++)
            c->memory[PLACES[i].address - MEMORY + k] = (uint8_t)(PLACES[i].value >> 8 * (PLACES[i].bytes - 1 - k));
}

/* ------------------------------------------------------------------- results */

static void put(chip *c, unsigned at, double number) {
    int64_t v = (int64_t)(number + (number < 0 ? -0.5 : 0.5));
    v = v > 65535 ? 65535 : v < -32768 ? -32768 : v;
    c->ram[at] = (uint8_t)v;
    c->ram[at + 1] = (uint8_t)(v >> 8);
}
static unsigned got(const chip *c, unsigned at) {
    return c->ram[at] | (unsigned)c->ram[at + 1] << 8;
}

/* Charge at rest, 0 to 1: the curve has the voltages at 0 to 100 % of discharge. */
static double charge_at(const chip *c, double millivolts) {
    double above = word(c, CURVE);
    if (millivolts >= above)
        return 1;
    for (unsigned i = 1; i <= 10; i++) {
        double below = word(c, CURVE + 2 * i);
        if (millivolts >= below)
            return 1 - (i - (millivolts - below) / (above - below)) / 10;
        above = below;
    }
    return 0;
}

/* To the next whole percent. */
static int percent_of(double part, double whole) {
    double percent = whole > 0 ? 100 * part / whole : 0;
    int down = (int)percent;
    return percent - down > 1e-9 ? down + 1 : down;
}

static double low_part(const chip *c) {
    return word(c, BATTERY_LOW) / 10e3;
}

/* The chip knows no more than one pulse a second. */
static void pulse(nh_part *p, chip *c) {
    if (byte_of(c, IO_CONFIG) & 1)
        return;
    nh_drive(p, PIN_GPOUT, word(c, CONFIG_B) & HIGH_IS_ACTIVE ? NH_Z : NH_LOW);
    c->pulse_ends = nh_now(p) + PULSE;
}

static void rest_pin(nh_part *p, const chip *c) {
    unsigned io = byte_of(c, IO_CONFIG);
    bool active = io & 1 && c->tripped, high = io & 1 ? io & 2 : word(c, CONFIG_B) & HIGH_IS_ACTIVE;
    nh_drive(p, PIN_GPOUT, active == high ? NH_Z : NH_LOW);
}

/* One of the flags that voltage and percent set and clear, as four bits of the configuration say; those
 * of an empty battery look downwards. */
static bool flag(const chip *c, bool was, unsigned enabled, unsigned at, bool down, double millivolts, int percent) {
    double set_volts = word(c, at), clear_volts = word(c, at + 2);
    int set_percent = (int)byte_of(c, at + 4), clear_percent = (int)byte_of(c, at + 5);
    bool set = (enabled & 1 && (down ? millivolts <= set_volts : millivolts >= set_volts)) ||
               (enabled & 4 && (down ? percent <= set_percent : percent >= set_percent));
    bool clear = (enabled & 2 && (down ? millivolts >= clear_volts : millivolts <= clear_volts)) ||
                 (enabled & 8 && (down ? percent >= clear_percent : percent <= clear_percent));
    return set || (was && !clear);
}

/* ------------------------------------------------------------------ counting */

/* Section 4.4.1. */
static bool charge_ends(chip *c, double millivolts, double milliamps) {
    double from = (double)word(c, CHARGING_VOLTAGE) - word(c, TAPER_VOLTAGE);
    if (milliamps <= 0 || c->average >= word(c, TAPER_CURRENT) || millivolts <= from) {
        c->window = 0;
        c->window_seconds = c->windows = 0;
        return false;
    }
    c->window += milliamps / 3600;
    if (++c->window_seconds < TAPER_SECONDS)
        return false;
    c->windows = c->window > TAPER_LEAST ? c->windows + 1 : 0;
    c->window = 0;
    c->window_seconds = 0;
    return c->windows == 2;
}

/* Section 1.1.3: what has been drawn since the battery was nearly full, and what is left at EDV2. */
static void learn(nh_part *p, chip *c) {
    double full = c->drawn + c->full * low_part(c);
    double least = c->full - 256, most = c->full + 512;
    full = full < least ? least : full > most ? most : full;
    if (word(c, GAUGING) & LIMITED && full > word(c, DESIGN))
        full = word(c, DESIGN);
    nh_note(p, "learns: a full charge is %.0f mAh and no longer %.0f mAh", full, c->full);
    c->full = full;
}

/* Section 1.1.4. */
static void look_for_the_end(nh_part *p, chip *c, double millivolts, double milliamps) {
    double design = word(c, DESIGN), parts[] = {low_part(c), 0.03, 0};
    if (c->below == 3)
        return;
    unsigned at = EDV0 + 3 * (2 - c->below);
    double limit = word(c, at);
    bool counts = -milliamps >= design / 32 && -milliamps <= word(c, OVERLOAD);
    c->low_seconds = counts && millivolts < limit ? c->low_seconds + 1 : 0;
    if (c->low_seconds >= byte_of(c, at + 2) && c->low_seconds) {
        bool warm = nh_ambient(p) >= byte_of(c, LEARNING_LOW) / 10.0;
        if (c->below == 0 && c->learns && warm && millivolts >= limit - 256 && -milliamps >= design * 3 / 32)
            learn(p, c);
        c->learns = false;
        if (c->remaining > c->full * parts[c->below])
            c->remaining = c->full * parts[c->below];
        c->below++;
        c->low_seconds = 0;
    } else if (c->learns && c->remaining < c->full * parts[c->below]) {
        c->remaining = c->full * parts[c->below];
    }
}

static void count(nh_part *p, chip *c, double millivolts, double milliamps) {
    if (!c->settled) {
        c->remaining = c->full * charge_at(c, millivolts);
        c->average = milliamps;
        c->settled = true;
        c->status |= RESTING_SEEN | RESTING_GOOD;
    }
    double drawn = -milliamps / 3600;
    c->average += (milliamps - c->average) * 17 / 256;
    c->passed += drawn;
    c->remaining -= drawn + c->full * byte_of(c, SELF_DISCHARGE) * 25e-6 / 86400;
    if (milliamps < 0) {
        if (!c->learns && !c->drawn && c->remaining + drawn >= c->full - word(c, NEAR_FULL) && !c->below) {
            c->learns = true;
            c->drawn = c->full - c->remaining - drawn;
            c->charged = 0;
        }
        c->drawn += drawn;
        c->cycle += drawn;
    } else if (milliamps > 0) {
        c->below = 0;
        c->charged += -drawn;
        if (c->charged >= CHARGE_AGAIN) {
            c->learns = false;
            c->drawn = 0;
        }
    }
    double whole = (word(c, GAUGING) & OF_FULL ? c->full : word(c, DESIGN)) * byte_of(c, CYCLE_PERCENT) / 100;
    if (whole > 0 && c->cycle >= whole) {
        c->cycle -= whole;
        c->cycles++;
    }
    look_for_the_end(p, c, millivolts, milliamps);
    c->remaining = c->remaining < 0 ? 0 : c->remaining > c->full ? c->full : c->remaining;
}

/* ------------------------------------------------------------------- showing */

static void set_bit(chip *c, unsigned bit, bool on) {
    c->status = on ? c->status | bit : c->status & ~bit;
}

static void judge(nh_part *p, chip *c, double millivolts, double milliamps, bool ended) {
    unsigned a = word(c, FLAGS_A), b = byte_of(c, FLAGS_B), was = c->status, config = word(c, CONFIG_B);
    double celsius = nh_ambient(p), slack = celsius_of(c, INHIBIT_SLACK), low = celsius_of(c, INHIBIT_LOW),
           high = celsius_of(c, INHIBIT_HIGH);
    if (ended) {
        c->status |= (a & 0x0800 ? STOP_CHARGE : 0u) | (a & 0x0400 ? CHARGED : 0u);
        if (word(c, GAUGING) & FULL_IS_REMAINING)
            c->remaining = c->full;
        c->passed = 0;
    }
    int percent = percent_of(c->remaining, c->full);
    set_bit(c, STOP_CHARGE, flag(c, c->status & STOP_CHARGE, a >> 4 & 15, TC, false, millivolts, percent));
    set_bit(c, STOP_DISCHARGE, flag(c, c->status & STOP_DISCHARGE, a & 15, TD, true, millivolts, percent));
    set_bit(c, CHARGED, flag(c, c->status & CHARGED, b >> 4 & 15, FC, false, millivolts, percent));
    set_bit(c, DISCHARGED, flag(c, c->status & DISCHARGED, b & 15, FD, true, millivolts, percent));

    if (milliamps < -(double)word(c, DISCHARGE_CURRENT))
        c->status |= DISCHARGING;
    else if (milliamps > -(double)word(c, QUIT_CURRENT))
        c->status &= ~(unsigned)DISCHARGING;

    c->down_seconds = millivolts <= word(c, DOWN_VOLTAGE) ? c->down_seconds + 1 : 0;
    if (c->down_seconds >= byte_of(c, DOWN_TIME) && c->down_seconds)
        c->status |= DOWN;
    else if (millivolts >= word(c, UP_VOLTAGE))
        c->status &= ~(unsigned)DOWN;

    bool charging = milliamps > word(c, CHARGE_CURRENT_FROM);
    unsigned hot = charging ? HOT_CHARGE : HOT_DISCHARGE, bit = charging ? TOO_HOT_CHARGE : TOO_HOT_DISCHARGE;
    bool is_hot = (charging || c->status & DISCHARGING) && celsius >= celsius_of(c, hot) && byte_of(c, hot + 2);
    c->hot_seconds = is_hot ? c->hot_seconds + 1 : 0;
    if (is_hot && c->hot_seconds >= byte_of(c, hot + 2))
        c->status |= bit;
    if (celsius <= celsius_of(c, HOT_CHARGE + 3))
        c->status &= ~(unsigned)TOO_HOT_CHARGE;
    if (celsius <= celsius_of(c, HOT_DISCHARGE + 3))
        c->status &= ~(unsigned)TOO_HOT_DISCHARGE;
    if (celsius < low || celsius > high)
        c->status |= INHIBITED;
    else if (celsius >= low + slack && celsius <= high - slack)
        c->status &= ~(unsigned)INHIBITED;
    set_bit(c, SLEEPS, c->asleep);

    /* Which events move GPOUT: table 4-6 and section 4.2.5. */
    int step = (int)byte_of(c, SOC_DELTA);
    unsigned rose = c->status & ~was;
    bool moved = c->percent >= 0 && step && (100 - percent) / step != (100 - c->percent) / step;
    if (moved || rose & DOWN || (config & ON_HOT && rose & (TOO_HOT_CHARGE | TOO_HOT_DISCHARGE)) ||
        (config & ON_LOW && (was ^ c->status) & STOP_DISCHARGE) ||
        (config & ON_CHANGE && step && (was ^ c->status) & DISCHARGING))
        pulse(p, c);
    c->percent = percent;
    if (byte_of(c, IO_CONFIG) & 1 &&
        (milliamps <= 0 ? c->remaining < got(c, TRIP_DISCHARGE) : c->remaining > got(c, TRIP_CHARGE)))
        c->tripped = true;
}

static void show_state(chip *c) {
    put(c, BATTERY_STATUS, c->status | (c->present ? PRESENT : 0));
    put(c, OPERATION_STATUS,
        (c->updating ? UPDATING : 0) | (c->tripped ? TRIPPED : 0) | (c->settled ? STARTED : 0) |
            (c->learns ? LEARNS : 0) | (c->below ? BELOW_EDV2 : 0) | (unsigned)c->access << 1 |
            (c->calibrates ? CALIBRATES : 0));
}

static double minutes(double mah, double milliamps) {
    double t = milliamps > 0 ? mah * 60 / milliamps : 65535;
    return t < 65534 || milliamps <= 0 ? t : 65534;
}

static void show(nh_part *p, chip *c, double millivolts, double milliamps) {
    double design = word(c, DESIGN), quit = word(c, QUIT_CURRENT), kelvin = nh_ambient(p) + 273.15;
    int16_t rate = (int16_t)got(c, AT_RATE);
    put(c, SOC, c->percent);
    put(c, REMAINING, c->remaining);
    put(c, FULL, c->full);
    put(c, VOLTAGE, millivolts);
    put(c, CURRENT, milliamps);
    put(c, AVERAGE_CURRENT, c->average);
    put(c, TEMPERATURE, kelvin * 10);
    put(c, INNER_TEMPERATURE, kelvin * 10);
    put(c, TIME_TO_EMPTY, minutes(c->remaining, c->average < -quit ? -c->average : 0));
    put(c, TIME_TO_FULL, minutes(c->full - c->remaining, c->average > quit ? c->average : 0));
    put(c, AT_RATE_TIME, minutes(c->remaining, rate < 0 ? -rate : 0));
    put(c, PASSED_CHARGE, c->passed > 0 ? c->passed : 0);
    put(c, POWER, millivolts * c->average / 1000);
    put(c, HEALTH, design > 0 && c->full < design ? percent_of(c->full, design) : 100);
    put(c, CYCLES, c->cycles);
    bool allowed = !(c->status & (INHIBITED | STOP_CHARGE));
    put(c, CHARGE_VOLTAGE, word(c, CHARGING_VOLTAGE));
    put(c, CHARGE_CURRENT, allowed ? word(c, CHARGING_CURRENT) : 0);
}

/* ------------------------------------------------------------------ measuring */

static void start_anew(nh_part *p, chip *c) {
    c->settled = c->learns = c->tripped = c->asleep = false;
    c->ticks = 0;
    c->millivolts = c->milliamps = c->average = c->passed = c->cycle = c->drawn = c->charged = c->window = 0;
    c->below = c->low_seconds = c->still_seconds = c->down_seconds = c->hot_seconds = c->skipped = 0;
    c->window_seconds = c->windows = 0;
    c->status = 0;
    c->percent = -1;
    c->full = word(c, FULL_CAPACITY);
    put(c, DESIGN_CAPACITY, word(c, DESIGN));
    put(c, TRIP_DISCHARGE, word(c, INIT_DISCHARGE));
    put(c, TRIP_CHARGE, word(c, INIT_CHARGE));
    if (word(c, CONFIG_A) & THERMISTOR)
        nh_fault(p, "a thermistor at BIN is chosen: this model knows the sensor inside only");
}

static bool battery(nh_part *p, const chip *c) {
    return word(c, CONFIG_A) & SENSE_BATTERY ? !nh_level(p, PIN_BIN) : c->told_present;
}

/* It sleeps after a time without current, and then shows something new every 20 s; more current, or
 * 30 mA between two looks, wakes it. Returns whether there is something new to show. */
static bool looks(nh_part *p, chip *c, double milliamps) {
    double size = milliamps < 0 ? -milliamps : milliamps, average = c->average < 0 ? -c->average : c->average;
    double least = word(c, SLEEP_CURRENT);
    bool still = word(c, CONFIG_A) & MAY_SLEEP && average < least && size < least;
    if (c->asleep && size <= WAKE_MILLIAMPS && ++c->skipped < SLEEP_SECONDS)
        return false;
    c->skipped = 0;
    c->still_seconds = still ? c->still_seconds + 1 : 0;
    bool sleeps = still && (c->asleep || c->still_seconds > byte_of(c, SLEEP_TIME));
    if (sleeps != c->asleep)
        nh_load(p, PIN_VDD, sleeps ? SLEEP_AMPS : RUN_AMPS);
    c->asleep = sleeps;
    return true;
}

static void obey_updates(nh_part *p, chip *c) {
    if (c->entered == 0x0090) {
        c->updating = true;
        c->update_seconds = 0;
    } else if (c->entered || (c->updating && ++c->update_seconds >= UPDATE_SECONDS)) {
        bool anew = c->entered == 0x0091;
        c->updating = false;
        if (anew)
            start_anew(p, c);
    }
    c->entered = 0;
}

static void second(nh_part *p, chip *c) {
    double millivolts = c->millivolts / TICKS, milliamps = c->milliamps / TICKS, dead = byte_of(c, DEADBAND);
    if (milliamps <= dead && milliamps >= -dead)
        milliamps = 0;
    c->ticks = 0;
    c->millivolts = c->milliamps = 0;
    obey_updates(p, c);
    bool present = battery(p, c);
    if (present != c->present) {
        if (present)
            start_anew(p, c);
        else if (word(c, CONFIG_B) & ON_REMOVAL && word(c, CONFIG_A) & SENSE_BATTERY)
            pulse(p, c);
        c->present = present;
        c->settled = c->settled && present;
    }
    if (present && !c->updating) {
        bool ended = c->settled && charge_ends(c, millivolts, milliamps);
        count(p, c, millivolts, milliamps);
        if (looks(p, c, milliamps) || ended) {
            judge(p, c, millivolts, milliamps, ended);
            show(p, c, millivolts, milliamps);
        }
    }
    show_state(c);
}

static void measure(nh_part *p, chip *c) {
    double volts = nh_volts(p, PIN_BAT), across = nh_volts(p, PIN_SRP) - nh_volts(p, PIN_SRN);
    across = across > 0.08 ? 0.08 : across < -0.08 ? -0.08 : across;
    c->millivolts += (volts < 6 ? volts : 6) * 1000;
    c->milliamps -= (across / SHUNT + 1e-3 * nh_stimulus(p, STIM_DEVIATION)) * 1000;
    if (++c->ticks == TICKS)
        second(p, c);
    if (nh_now(p) >= c->pulse_ends)
        rest_pin(p, c);
}

/* ------------------------------------------------------------------ commands */

static void reset(nh_part *p, chip *c) {
    load_defaults(c);
    for (unsigned i = 0; i < sizeof c->ram; i++)
        c->ram[i] = 0;
    c->access = word(c, CONFIG_B) & SEAL ? SEALED : UNSEALED;
    c->pointing = c->answered = c->updating = c->calibrates = c->present = c->told_present = false;
    c->before = 0;
    c->entered = 0;
    c->cycles = 0;
    start_anew(p, c);
    show_state(c);
    rest_pin(p, c);
    nh_load(p, PIN_VDD, RUN_AMPS);
    c->awake = nh_now(p) + WAKE_TIME;
    c->next = c->awake + TICK;
    c->pulse_ends = NH_NEVER;
}

/* `n` bytes of an answer behind the subcommand. */
static void answer(chip *c, unsigned asked, const uint8_t *data, unsigned n) {
    unsigned sum = (asked & 0xff) + (asked >> 8);
    c->ram[COMMAND] = (uint8_t)asked;
    c->ram[COMMAND + 1] = (uint8_t)(asked >> 8);
    for (unsigned i = 0; i < 32; i++) {
        c->ram[BLOCK + i] = i < n ? data[i] : 0;
        sum += c->ram[BLOCK + i];
    }
    c->ram[CHECKSUM] = (uint8_t)~sum;
    c->ram[LENGTH] = (uint8_t)(n + 4);
}

static void answer_word(chip *c, unsigned asked, unsigned v) {
    const uint8_t data[] = {(uint8_t)v, (uint8_t)(v >> 8)};
    answer(c, asked, data, sizeof data);
}

/* A block of the data memory, to be read and changed. */
static void open_block(nh_part *p, chip *c, unsigned at) {
    uint8_t data[32];
    if (c->access == SEALED)
        return;
    if (at < MEMORY || at >= MEMORY_END)
        nh_note(p, "0x%04x is no place in the data memory that this model knows: it reads 0", at);
    for (unsigned i = 0; i < sizeof data; i++)
        data[i] = at + i >= MEMORY && at + i < MEMORY_END ? c->memory[at + i - MEMORY] : 0;
    answer(c, at, data, sizeof data);
}

static void write_block(nh_part *p, chip *c) {
    unsigned at = got(c, COMMAND), length = c->ram[LENGTH], sum = c->ram[COMMAND] + c->ram[COMMAND + 1];
    if (length < 5 || length > 36 || at < MEMORY || at >= MEMORY_END)
        return;
    for (unsigned i = 0; i < length - 4; i++)
        sum += c->ram[BLOCK + i];
    if ((uint8_t)~sum != c->ram[CHECKSUM]) {
        nh_note(p, "the checksum of the block at 0x%04x is wrong: nothing is written", at);
    } else if (c->access != FULL_ACCESS || !c->updating) {
        nh_note(p, "the data memory takes something only with full access and in the update of the configuration");
    } else {
        for (unsigned i = 0; i < length - 4 && at + i < MEMORY_END; i++)
            c->memory[at + i - MEMORY] = c->ram[BLOCK + i];
    }
}

static void obey(nh_part *p, chip *c, unsigned asked, bool control) {
    unsigned before = c->before;
    c->before = (uint16_t)asked;
    if (asked >= 0x4000 && asked < 0xffff) {
        open_block(p, c, asked);
        return;
    }
    switch (asked) {
    case 0x0001:
        answer_word(c, asked, word(c, DEVICE_TYPE));
        c->answered = control;
        break;
    case 0x000d:
    case 0x000e:
        c->told_present = asked == 0x000d;
        break;
    case 0x002d:
        c->calibrates = c->access != SEALED && !c->calibrates;
        break;
    case 0x0030:
        c->access = SEALED;
        break;
    case 0x0041:
        if (c->access != SEALED)
            reset(p, c);
        break;
    case 0x0054:
        answer_word(c, asked, got(c, OPERATION_STATUS));
        break;
    case 0x0090:
        if (c->access == SEALED)
            nh_note(p, "it is sealed: no update of the configuration");
        else
            c->entered = asked;
        break;
    case 0x0091:
    case 0x0092:
        if (c->updating)
            c->entered = asked;
        break;
    /* As in the example of chapter 6; section 3.3 says 0x8000 twice. */
    case 0x3672:
        if (before == 0x0414 && c->access == SEALED)
            c->access = UNSEALED;
        break;
    case 0xffff:
        if (before == 0xffff && c->access == UNSEALED)
            c->access = FULL_ACCESS;
        break;
    default:
        break;
    }
    show_state(c);
}

static bool written(nh_part *p, chip *c, unsigned at, uint8_t byte) {
    bool block = at >= COMMAND && at <= LENGTH, trip = at >= TRIP_DISCHARGE && at < TRIP_CHARGE + 2;
    if (at > AT_RATE + 1 && !block && !trip)
        return false;
    c->ram[at] = byte;
    if (at == CONTROL + 1 || at == COMMAND + 1)
        obey(p, c, got(c, at - 1), at == CONTROL + 1);
    if (at == LENGTH)
        write_block(p, c);
    if (trip && at & 1) {
        c->tripped = false;
        rest_pin(p, c);
    }
    return true;
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    reset(p, c);
    nh_wake_at(p, c->next);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (nh_now(p) >= c->pulse_ends) {
        c->pulse_ends = NH_NEVER;
        rest_pin(p, c);
    }
    if (nh_now(p) >= c->next) {
        c->next = nh_now(p) + TICK;
        measure(p, c);
    }
    nh_wake_at(p, c->pulse_ends < c->next ? c->pulse_ends : c->next);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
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
    if (c->pointer <= CONTROL + 1) {
        byte = c->answered ? (c->pointer ? 0xff : 0xa5) : 0;
        c->answered = c->answered && !c->pointer;
    }
    c->pointer = (c->pointer + 1) & 127;
    return byte;
}

static void i2c_stop(nh_part *p, void *state, int port) {
    chip *c = state;
    (void)port;
    c->freed = nh_now(p);
    nh_wake_at(p, c->pulse_ends < c->next ? c->pulse_ends : c->next);
}

const nh_model bq27220 = {
    .name = "bq27220",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
