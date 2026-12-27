/* MAX17048, after 19-6171 Rev 7. The gauge itself is an estimate, see package.nhl. */
#include <math.h>

#include "nh_model.h"

#define REGMAP_NEXT 1
#include "model/regmap/regmap.h"
#include "nh_math.h"

enum {
    VCELL = 0x02,
    SOC = 0x04,
    MODE = 0x06,
    HIBRT = 0x0a,
    CONFIG = 0x0c,
    VALRT = 0x14,
    CRATE = 0x16,
    VRESET = 0x18,
    STATUS = 0x1a,
    CMD = 0xfe,
};
enum { QUICK_START = 0x4000, MAY_SLEEP = 0x2000, HIBERNATES = 0x1000 };
enum { SLEEP = 0x80, ON_CHANGE = 0x40, ALERT = 0x20 };
enum { ON_RESET = 0x4000, CHANGED = 0x2000, IS_LOW = 0x1000, WAS_RESET = 0x0800, UNDER = 0x0400, OVER = 0x0200 };

#define FIRST_VOLTS (17 * NH_MS)
#define FIRST_CHARGE (175 * NH_MS)
#define SAMPLE (250 * NH_MS)
#define SAMPLE_ASLEEP (45 * NH_S)
#define TIME_TO_HIBERNATE (360 * NH_S)
#define ADC_STEP 1.25e-3
#define VCELL_STEP 78.125e-6
#define RATE_STEP 0.208 /* percent an hour */
#define FOLLOWS 1200.0  /* seconds */
#define RUN_AMPS 23e-6
#define HIBERNATE_AMPS 4e-6
#define SLEEP_AMPS 0.5e-6

typedef struct chip {
    regmap map;
    nh_time next, sampled, quiet_since;
    double most;   /* the highest voltage of the first samples */
    double rest;   /* what the cell would have without a load */
    double charge; /* percent */
    double told;   /* the charge when a change was last told */
    uint8_t starting;
    bool known, was_low, below, asleep, again;
} chip;

static double charge_of(double volts) {
    static const double VOLTS[] = {3.0, 3.55, 3.68, 3.82, 3.98, 4.2};
    if (volts <= VOLTS[0])
        return 0;
    for (int i = 1; i < 6; i++)
        if (volts < VOLTS[i])
            return 20 * (i - 1 + (volts - VOLTS[i - 1]) / (VOLTS[i] - VOLTS[i - 1]));
    return 100;
}

static bool hibernates(nh_part *p, const chip *c) {
    return regmap_get(p, &c->map, MODE) & HIBERNATES;
}

static void rest_or_run(nh_part *p, chip *c) {
    nh_tune(p, ELEM_OWN_AMPS, c->asleep ? SLEEP_AMPS : hibernates(p, c) ? HIBERNATE_AMPS : RUN_AMPS);
}

static void hibernate(nh_part *p, chip *c, bool on) {
    uint64_t mode = regmap_get(p, &c->map, MODE);
    regmap_set(p, &c->map, MODE, on ? mode | HIBERNATES : mode & ~(uint64_t)HIBERNATES);
    c->quiet_since = nh_now(p);
    rest_or_run(p, c);
}

static void alert(nh_part *p, chip *c, unsigned why) {
    regmap_set(p, &c->map, STATUS, regmap_get(p, &c->map, STATUS) | why);
    regmap_set(p, &c->map, CONFIG, regmap_get(p, &c->map, CONFIG) | ALERT);
    nh_drive(p, PIN_ALRT, NH_LOW);
}

/* The first 17 ms: the highest of 16 samples is taken for the voltage at rest. */
static void quick_start(nh_part *p, chip *c) {
    c->starting = 16;
    c->most = 0;
    c->next = nh_now(p) + NH_MS;
    hibernate(p, c, false);
}

static void tell(nh_part *p, chip *c, double rate) {
    unsigned config = (unsigned)regmap_get(p, &c->map, CONFIG);
    double steps = round(rate / RATE_STEP);
    c->charge = charge_of(c->rest);
    regmap_set(p, &c->map, SOC, (uint64_t)floor(c->charge * 256));
    regmap_set(p, &c->map, CRATE, (uint16_t)(int16_t)fmax(-32768, fmin(32767, steps)));
    bool low = c->charge < 32 - (config & 0x1f);
    if (low && !c->was_low)
        alert(p, c, IS_LOW);
    c->was_low = low;
    if (!c->known)
        c->told = c->charge;
    c->known = true;
    if (fabs(c->charge - c->told) >= 1 && config & ON_CHANGE) {
        c->told = c->charge;
        alert(p, c, CHANGED);
    }
}

static void sample(nh_part *p, chip *c) {
    nh_time now = nh_now(p);
    double volts = ADC_STEP * nh_converted(p, PIN_VDD, (uint32_t)round(nh_volts(p, PIN_VDD) / ADC_STEP), 4095);
    if (c->starting) {
        c->most = fmax(c->most, volts);
        c->next = now + (--c->starting ? NH_MS : FIRST_CHARGE + NH_MS);
        if (!c->starting) {
            c->rest = c->most;
            c->known = false;
            c->sampled = now;
            regmap_set(p, &c->map, VCELL, (uint64_t)round(volts / VCELL_STEP));
        }
        return;
    }
    regmap_set(p, &c->map, VCELL, (uint64_t)round(volts / VCELL_STEP));
    double seconds = (double)(now - c->sampled) / NH_S, before = charge_of(c->rest);
    c->sampled = now;
    c->rest += (volts - c->rest) * (1 - nh_exp(-seconds / FOLLOWS));
    double rate = seconds > 0 ? (charge_of(c->rest) - before) / seconds * 3600 : 0;
    tell(p, c, rate);

    unsigned limits = (unsigned)regmap_get(p, &c->map, VALRT);
    if (volts < (limits >> 8) * 20e-3)
        alert(p, c, UNDER);
    if (volts > (limits & 0xff) * 20e-3)
        alert(p, c, OVER);

    /* Another cell: the charge of the last one says nothing about it. */
    bool below = volts < (double)(regmap_get(p, &c->map, VRESET) >> 9) * 40e-3;
    if (c->below && !below) {
        if (regmap_get(p, &c->map, STATUS) & ON_RESET)
            alert(p, c, WAS_RESET);
        c->below = false;
        quick_start(p, c);
        return;
    }
    c->below = below;

    unsigned hibrt = (unsigned)regmap_get(p, &c->map, HIBRT);
    bool always = hibrt == 0xffff, never = !hibrt;
    if (never || (!always && fabs(c->rest - volts) > (hibrt & 0xff) * 1.25e-3)) {
        if (hibernates(p, c))
            hibernate(p, c, false);
        c->quiet_since = now;
    } else if (!always && fabs(rate) >= (hibrt >> 8) * RATE_STEP) {
        c->quiet_since = now;
    }
    if (!hibernates(p, c) && !never && (always || now - c->quiet_since > TIME_TO_HIBERNATE))
        hibernate(p, c, true);
    c->next = now + (hibernates(p, c) ? SAMPLE_ASLEEP : SAMPLE);
}

static void start(nh_part *p, chip *c) {
    *c = (chip){0};
    regmap_reset(p, &c->map, 0);
    nh_drive(p, PIN_ALRT, NH_Z);
    quick_start(p, c);
    nh_wake_at(p, c->next);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    nh_drive(p, PIN_ALRT, NH_Z);
    if (on)
        start(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (!c->asleep && nh_now(p) >= c->next)
        sample(p, c);
    nh_wake_at(p, c->asleep ? NH_NEVER : c->next);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin != PIN_QSTRT || !high || c->asleep)
        return;
    quick_start(p, c);
    nh_wake_at(p, c->next);
}

static void sleep_or_wake(nh_part *p, chip *c) {
    bool sleeps = regmap_get(p, &c->map, MODE) & MAY_SLEEP && regmap_get(p, &c->map, CONFIG) & SLEEP;
    if (sleeps == c->asleep)
        return;
    c->asleep = sleeps;
    /* Of the time asleep it knows nothing. */
    c->sampled = nh_now(p);
    c->next = c->sampled + SAMPLE;
    rest_or_run(p, c);
}

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}
static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    (void)p, (void)state, (void)address, (void)value;
}
static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == MODE && value & QUICK_START)
        quick_start(p, c);
    if (address == CONFIG) {
        /* Firmware can take the alert back and not raise it. */
        bool raised = value & ALERT && nh_level(p, PIN_ALRT) == false;
        if (!raised) {
            regmap_set(p, &c->map, CONFIG, value & ~(uint64_t)ALERT);
            nh_drive(p, PIN_ALRT, NH_Z);
        }
    }
    if (address == MODE || address == CONFIG)
        sleep_or_wake(p, c);
    c->again = address == CMD && value == 0x5400;
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    (void)port;
    return regmap_start(p, state, &((chip *)state)->map, read);
}
static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    bool taken = regmap_write(p, state, &c->map, byte);
    if (c->again) {
        /* As if the supply had gone; the last byte stays without an answer. */
        start(p, c);
        return false;
    }
    nh_wake_at(p, c->asleep ? NH_NEVER : c->next);
    return taken;
}
static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return regmap_next(p, state, &((chip *)state)->map);
}
static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    regmap_stop(p, state, &((chip *)state)->map);
}

const nh_model max17048 = {
    .name = "max17048",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
