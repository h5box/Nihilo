/* Sensirion SHT40-AD1B, after the SHT4x datasheet, version 7.3.
 *
 * The knobs `temperature` and `humidity` are those of the air at the sensing
 * element. How slowly they follow the air of a room is a matter of the housing
 * and left to whoever turns them. */
#include "nh_model.h"

/* Commands that measure: typical and longest time, and the repeatability, which
 * is three standard deviations. */
static const struct precision {
    uint8_t code;
    uint16_t us, longest_us;
    double celsius, percent;
} PRECISION[] = {
    {0xfd, 6900, 8300, 0.04, 0.08},
    {0xf6, 3700, 4500, 0.07, 0.15},
    {0xe0, 1300, 1600, 0.10, 0.25},
};

/* Commands that heat first, with nominal figures at 3.3 V. */
static const struct heating {
    uint8_t code;
    uint16_t ms, longest_ms;
    double watts, amps;
} HEATING[] = {
    {0x39, 1000, 1100, 0.200, 0.060}, {0x32, 100, 110, 0.200, 0.060},   {0x2f, 1000, 1100, 0.110, 0.033},
    {0x24, 100, 110, 0.110, 0.033},   {0x1e, 1000, 1100, 0.020, 0.006}, {0x15, 100, 110, 0.020, 0.006},
};
enum { PRECISIONS = 3, HEATINGS = 6 };

enum { READ_SERIAL = 0x89, SOFT_RESET = 0x94, GENERAL_RESET = 0x06 };

/* Typical currents. */
#define STARTING_AMPS 50e-6
#define IDLE_AMPS 0.08e-6
#define MEASURING_AMPS 320e-6

/* Typical accuracy. */
#define ACCURACY_CELSIUS 0.2
#define ACCURACY_PERCENT 1.8

/* The chip against the air with the die pad not soldered, as recommended. For the
 * time it takes only the response to a change of the air is published. */
#define KELVIN_PER_WATT 357
#define TIME_CONSTANT 2.0

#define LEAST_VOLTS 1.08
#define FASTEST_VOLTS_PER_MS 20
#define SLEW_TIME (10 * NH_US)
#define HOTTEST_AIR 65
#define HOTTEST_CHIP 125

typedef enum { STARTING, RESETTING, IDLE, SEARCHING, HEATING_UP, MEASURING } phase;

typedef struct sensor {
    uint8_t phase;
    uint8_t precision; /* row of PRECISION */
    nh_time until;     /* end of the phase */

    bool ready; /* `answer` has not been fetched yet */
    uint8_t answer[6];
    uint8_t position; /* of the transfer, in bytes */

    /* The chip is `excess` warmer than the air at `at`, and tends to `goal`. */
    double excess, goal;
    nh_time at;
    double heater_amps;
    nh_time on_since, heated, started;
    double first_volts; /* of the supply when it came */

    uint32_t noise;
    uint8_t said; /* bits of the list below */
} sensor;

/* Notes that are worth reading once. */
enum { TOO_EARLY = 1, TOO_BUSY = 2, NO_RESULT = 4, TOO_HOT_FOR_LONG = 8, LOW_SUPPLY = 16 };

static bool first(sensor *s, uint8_t what) {
    bool is = !(s->said & what);
    s->said |= what;
    return is;
}

/* A knob, whatever somebody has set it to. */
static double knob(nh_part *p, int index, double low, double high) {
    double v = nh_stimulus(p, index);
    return v > low ? (v < high ? v : high) : low;
}
static double air_celsius(nh_part *p) {
    return knob(p, STIM_TEMPERATURE, -100, 200);
}

/* e^x for x up to 0. That of the C library differs between processors. */
static double exponential(double x) {
    double sum = 1, term = 1;
    if (x < -40)
        return 0;
    x /= 512;
    for (int i = 1; i < 6; i++) {
        term *= x / i;
        sum += term;
    }
    for (int i = 0; i < 9; i++)
        sum *= sum;
    return sum;
}

/* Between -1 and 1, one third in the root mean square. */
static double scatter(sensor *s) {
    double sum = 0;
    for (int i = 0; i < 3; i++) {
        s->noise ^= s->noise << 13;
        s->noise ^= s->noise >> 17;
        s->noise ^= s->noise << 5;
        sum += s->noise / 2147483648.0 - 1;
    }
    return sum / 3;
}

/* ------------------------------------------------------------------ the chip */

static double excess(nh_part *p, const sensor *s) {
    double seconds = (double)(nh_now(p) - s->at) / (double)NH_S;
    return s->goal + (s->excess - s->goal) * exponential(-seconds / TIME_CONSTANT);
}

static void set_heater(nh_part *p, sensor *s, double watts, double amps) {
    s->excess = excess(p, s);
    s->at = nh_now(p);
    if (s->heater_amps > 0)
        s->heated += nh_now(p) - s->on_since;
    s->on_since = nh_now(p);
    s->goal = watts * KELVIN_PER_WATT;
    s->heater_amps = amps;
}

static void set_load(nh_part *p, const sensor *s) {
    static const double amps[] = {
        [STARTING] = STARTING_AMPS, [RESETTING] = STARTING_AMPS, [IDLE] = IDLE_AMPS, [SEARCHING] = IDLE_AMPS,
        [HEATING_UP] = 0,           [MEASURING] = MEASURING_AMPS};
    nh_load(p, PIN_VDD, amps[s->phase] + s->heater_amps);
}

static void enter(nh_part *p, sensor *s, phase next, nh_time time) {
    s->phase = next;
    s->until = nh_now(p) + time;
    set_load(p, s);
    nh_wake_at(p, next == IDLE ? NH_NEVER : s->until);
}

/* From the typical to the longest time, as the knob says. */
static nh_time duration(nh_part *p, double typical, double longest, nh_time unit) {
    return (nh_time)((typical + (longest - typical) * knob(p, STIM_SLOWNESS, 0, 1)) * (double)unit);
}

static uint8_t checksum(const uint8_t *word) {
    unsigned crc = 0xff;
    for (int i = 0; i < 16; i++) {
        if (i % 8 == 0)
            crc ^= word[i / 8];
        crc = crc & 0x80 ? (crc << 1 ^ 0x31) & 0xff : crc << 1;
    }
    return (uint8_t)crc;
}

static void put_answer(sensor *s, unsigned first, unsigned second) {
    uint8_t *a = s->answer;
    a[0] = (uint8_t)(first >> 8), a[1] = (uint8_t)first, a[2] = checksum(a);
    a[3] = (uint8_t)(second >> 8), a[4] = (uint8_t)second, a[5] = checksum(a + 3);
    s->ready = true;
}

static unsigned ticks(double value, double offset, double span) {
    double t = (value - offset) / span * 65535 + 0.5;
    return t > 0 ? (t < 65535 ? (unsigned)t : 65535) : 0;
}

/* The same vapour at the higher temperature of the chip is less humidity
 * (Sensirion's design guide, equation 1). */
static double humidity_at(double percent, double air, double chip) {
    double x = 17.62 * 243.21 * (air - chip) / ((243.21 + air) * (243.21 + chip));
    return percent * exponential(x);
}

static void measure(nh_part *p, sensor *s) {
    const struct precision *of = &PRECISION[s->precision];
    double air = air_celsius(p), chip = air + excess(p, s);
    double percent = humidity_at(knob(p, STIM_HUMIDITY, 0, 1) * 100, air, chip);
    double off = knob(p, STIM_DEVIATION, -10, 10), noise = knob(p, STIM_NOISE, 0, 100);
    if (chip > HOTTEST_CHIP)
        nh_fault(p, "the heater has brought the chip to %.0f C, more than %d are too much for it", chip, HOTTEST_CHIP);
    chip += off * ACCURACY_CELSIUS + noise * of->celsius * scatter(s);
    percent += off * ACCURACY_PERCENT + noise * of->percent * scatter(s);
    put_answer(s, ticks(chip, -45, 175), ticks(percent, -6, 125));
}

/* ------------------------------------------------------------------ commands */

static void start_measuring(nh_part *p, sensor *s, uint8_t precision) {
    const struct precision *of = &PRECISION[precision];
    s->precision = precision;
    enter(p, s, MEASURING, duration(p, of->us, of->longest_us, NH_US));
}

/* More than a tenth of the time wears the sensor out. Nothing can be said about
 * that after one pulse. */
static void check_duty(nh_part *p, sensor *s) {
    if (s->heated < 5 * NH_S || s->heated < (nh_now(p) - s->started) / 10 || !first(s, TOO_HOT_FOR_LONG))
        return;
    nh_note(p, "the heater has been on for %.0f of %.0f s, it is made for a tenth of the time",
            (double)s->heated / NH_S, (double)(nh_now(p) - s->started) / NH_S);
}

static void start_heating(nh_part *p, sensor *s, const struct heating *h) {
    double volts = nh_volts(p, PIN_VDD);
    double share = volts > 0 ? volts / 3.3 : 0; /* the heater is a resistor */
    if (air_celsius(p) >= HOTTEST_AIR)
        nh_fault(p, "heater switched on at %.1f C, allowed is less than %d", air_celsius(p), HOTTEST_AIR);
    check_duty(p, s);
    set_heater(p, s, h->watts * share * share, h->amps * share);
    enter(p, s, HEATING_UP, duration(p, h->ms, h->longest_ms, NH_MS));
}

static void soft_reset(nh_part *p, sensor *s) {
    set_heater(p, s, 0, 0);
    s->ready = false;
    enter(p, s, RESETTING, NH_MS); /* only the longest time is known */
}

static void check_supply(nh_part *p, sensor *s) {
    double volts = nh_volts(p, PIN_VDD);
    if (volts < LEAST_VOLTS && first(s, LOW_SUPPLY))
        nh_note(p, "supply of %.2f V, specified from %.2f V on", volts, LEAST_VOLTS);
}

/* Of the supply as it comes. Later changes are not watched. */
static void check_slew(nh_part *p, sensor *s) {
    double slew = (nh_volts(p, PIN_VDD) - s->first_volts) / ((double)SLEW_TIME / NH_MS);
    if (slew > FASTEST_VOLTS_PER_MS)
        nh_note(p,
                "the supply comes at %.0f V/ms; more than %d may reset it: wait a millisecond before the first command",
                slew, FASTEST_VOLTS_PER_MS);
}

static bool carry_out(nh_part *p, sensor *s, uint8_t code) {
    for (uint8_t i = 0; i < PRECISIONS; i++)
        if (PRECISION[i].code == code) {
            start_measuring(p, s, i);
            return true;
        }
    for (int i = 0; i < HEATINGS; i++)
        if (HEATING[i].code == code) {
            start_heating(p, s, &HEATING[i]);
            return true;
        }
    if (code == READ_SERIAL) {
        enter(p, s, SEARCHING, NH_MS); /* no time is known */
        return true;
    }
    nh_fault(p, "0x%02x is not a command", code);
    return false;
}

/* What becomes of a command while it is busy is not published. This one refuses
 * it, and what it was doing goes on. */
static bool take_command(nh_part *p, sensor *s, uint8_t code) {
    if (code == SOFT_RESET) {
        soft_reset(p, s);
        return true;
    }
    if (s->phase != IDLE) {
        if (first(s, TOO_BUSY))
            nh_note(p, "command 0x%02x while it is busy: only a soft reset is possible then", code);
        return false;
    }
    s->ready = false;
    check_supply(p, s);
    return carry_out(p, s, code);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    sensor *s = state;
    if (!on)
        return;
    s->noise = 0x5eed1234;
    s->at = s->started = nh_now(p);
    enter(p, s, STARTING, duration(p, 300, 1000, NH_US));
    s->first_volts = nh_volts(p, PIN_VDD);
    nh_wake_at(p, nh_now(p) + SLEW_TIME);
}

static void wake(nh_part *p, void *state) {
    sensor *s = state;
    if (s->phase == STARTING && nh_now(p) < s->until) {
        check_slew(p, s);
        nh_wake_at(p, s->until);
        return;
    }
    if (s->phase == HEATING_UP) {
        start_measuring(p, s, 0); /* the heater stays on for it */
        return;
    }
    if (s->phase == MEASURING) {
        measure(p, s);
        set_heater(p, s, 0, 0);
    }
    if (s->phase == SEARCHING)
        put_answer(s, 0x0e5c, 0xa317); /* serial number of the only one there is */
    enter(p, s, IDLE, 0);
}

static bool may_read(nh_part *p, sensor *s) {
    if (s->phase != IDLE)
        return false;
    if (!s->ready && first(s, NO_RESULT))
        nh_note(p, "read without a result: there is one after a command, and it can be read once");
    return s->ready;
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    sensor *s = state;
    (void)port;
    s->position = 0;
    if (s->phase == STARTING && first(s, TOO_EARLY))
        nh_note(p, "addressed %.0f us after the supply came, ready after %.0f us",
                (double)(nh_now(p) - s->started) / NH_US, (double)(s->until - s->started) / NH_US);
    if (s->phase == STARTING || s->phase == RESETTING)
        return false;
    if (!read)
        return true;
    if (!may_read(p, s))
        return false;
    s->ready = false;
    return true;
}

static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    sensor *s = state;
    (void)port;
    if (s->position == 0) {
        s->position = 1;
        return take_command(p, s, byte);
    }
    nh_fault(p, "0x%02x after a command: they are one byte long", byte);
    return false;
}

static uint8_t i2c_read(nh_part *p, void *state, int port) {
    sensor *s = state;
    (void)p, (void)port;
    return s->position < 6 ? s->answer[s->position++] : 0xff;
}

static bool i2c_general(nh_part *p, void *state, int port, uint8_t byte) {
    sensor *s = state;
    (void)port;
    if (byte != GENERAL_RESET || s->phase == STARTING || s->phase == RESETTING)
        return false;
    soft_reset(p, s);
    return true;
}

const nh_model sht40 = {
    .name = "sht40",
    .state_size = sizeof(sensor),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_general = i2c_general,
};
