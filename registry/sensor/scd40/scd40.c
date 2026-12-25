/* Sensirion SCD40, after the datasheet of the SCD4x, version 1.7.
 *
 * The knobs are what the air is like. CO2 is followed with the 60 s that the sheet gives,
 * temperature and humidity at once: how fast they are is a matter of the housing. An
 * estimate is how long a peak of the current lasts: so long that its mean is the published
 * one. Left out: noise; the compensation by pressure and altitude, whose numbers are kept and
 * change nothing, for the knob is what a right setting gives; the self-calibration and the
 * recalibration, which is told; and the memory: what is stored is gone with the supply. */
#include "model/sensirion/sensirion.h"
#include "nh_math.h"

#include <math.h>

enum {
    START = 0x21b1,
    START_LOW_POWER = 0x21ac,
    READ = 0xec05,
    STOP = 0x3f86,
    IS_READY = 0xe4b8,
    PRESSURE = 0xe000,
    SET_OFFSET = 0x241d,
    RECALIBRATE = 0x362f,
    PERSIST = 0x3615,
    GET_SERIAL = 0x3682,
    SELF_TEST = 0x3639,
    FACTORY_RESET = 0x3632,
    REINIT = 0x3646,
    GET_VARIANT = 0x202f,
};

/* The settings: how to write and read them, and what they are at first. */
enum { OFFSET, ALTITUDE, SELF_CALIBRATION, TARGET, SETTINGS };
static const struct {
    uint16_t set, get, first;
} SETTING[SETTINGS] = {
    {SET_OFFSET, 0x2318, 0x05da}, /* 4 C */
    {0x2427, 0x2322, 0},
    {0x2416, 0x2313, 1},
    {0x243a, 0x233f, 400},
};

#define TIME_CONSTANT 60.0
#define IDLE_AMPS 0.2e-3 /* an estimate, below the mean of a shot in 5 minutes */

typedef struct chip {
    sensirion bus;
    nh_time busy, peak, next; /* ends of a command and of a peak, and the next result, or NH_NEVER */
    uint16_t doing;           /* a command that has an answer or takes its time */
    uint16_t setting[SETTINGS], stored[SETTINGS], pressure;
    uint16_t result[3];
    bool ready, running, low_power;
    double ppm; /* that the sensor feels */
    nh_time at;
} chip;

static double air(nh_part *p) {
    return sensirion_knob(p, STIM_CO2, 0, 40000);
}
static void follow(nh_part *p, chip *c) {
    double seconds = (double)(nh_now(p) - c->at) / NH_S;
    c->ppm += (air(p) - c->ppm) * (1 - nh_exp(-seconds / TIME_CONSTANT));
    c->at = nh_now(p);
}

static void update(nh_part *p, chip *c) {
    /* 175 mA at 3.3 V and 115 mA at 5 V. */
    double peak = 175e-3 - (nh_volts(p, PIN_VDD) - 3.3) * 60e-3 / 1.7;
    nh_load(p, PIN_VDD, IDLE_AMPS);
    nh_load(p, PIN_VDDH, c->peak != NH_NEVER ? peak - IDLE_AMPS : 0);
    nh_time first = c->busy < c->peak ? c->busy : c->peak;
    nh_wake_at(p, c->next < first ? c->next : first);
}

static void take(nh_part *p, chip *c, double ms) {
    c->busy = nh_now(p) + (nh_time)(ms * NH_MS);
}

static void measure(nh_part *p, chip *c) {
    /* 15 mA on average over 5 s at 3.3 V, and 3.2 mA over 30 s. */
    c->next = nh_now(p) + (c->low_power ? 30 : 5) * NH_S;
    c->peak = nh_now(p) + (nh_time)((c->low_power ? 515 : 424) * NH_MS);
}

static void halt(chip *c) {
    c->running = c->ready = false;
    c->next = c->peak = NH_NEVER;
}

static void finish(nh_part *p, chip *c) {
    double off = sensirion_knob(p, STIM_DEVIATION, -3, 3);
    double celsius = sensirion_knob(p, STIM_TEMPERATURE, -20, 70), part = sensirion_knob(p, STIM_HUMIDITY, 0, 1);
    bool best = celsius >= 15 && celsius <= 35 && part >= 0.2 && part <= 0.65;
    follow(p, c);
    double ppm = c->ppm + off * (50 + 0.05 * c->ppm);
    celsius += off * (best ? 0.8 : 1.5);
    part += off * (best ? 0.06 : 0.09);
    /* The knob is what the sensor reads with the offset it leaves the factory with. */
    celsius -= (c->setting[OFFSET] - SETTING[OFFSET].first) * 175 / 65535.0;
    c->result[0] = (uint16_t)(ppm > 0 ? (ppm < 40000 ? ppm + 0.5 : 40000) : 0);
    c->result[1] = (uint16_t)sensirion_celsius(celsius, 65535);
    c->result[2] = (uint16_t)sensirion_ticks(part, 65535);
    c->ready = true;
}

/* ------------------------------------------------------------------ commands */

static int setting(unsigned command, bool *sets) {
    for (int i = 0; i < SETTINGS; i++) {
        *sets = command == SETTING[i].set;
        if (*sets || command == SETTING[i].get)
            return i;
    }
    return -1;
}

static int sensirion_words(nh_part *p, void *state, unsigned command) {
    const chip *c = state;
    bool sets = false;
    int which = setting(command, &sets);
    switch (command) {
    case READ:
    case STOP:
    case IS_READY:
        return 0;
    case PRESSURE:
        return 1;
    case START:
    case START_LOW_POWER:
    case PERSIST:
    case GET_SERIAL:
    case SELF_TEST:
    case FACTORY_RESET:
    case REINIT:
    case GET_VARIANT:
    case RECALIBRATE:
        break;
    default:
        if (which < 0)
            return SENSIRION_NO;
    }
    if (c->running) {
        nh_note(p, "command 0x%04x while it measures, which it takes only when it has been stopped", command);
        return SENSIRION_NO;
    }
    return sets || command == RECALIBRATE ? 1 : 0;
}

static void sensirion_command(nh_part *p, void *state, unsigned command, const uint16_t *word, int words) {
    chip *c = state;
    bool sets = false;
    int which = setting(command, &sets);
    if (words < 0 || ((sets || command == RECALIBRATE) && words == 0))
        return;
    sensirion_clear(&c->bus);
    c->doing = 0;
    take(p, c, 1);
    if (sets) {
        c->setting[which] = word[0];
    } else if (which >= 0) {
        c->doing = (uint16_t)command;
    } else if (command == PRESSURE && words == 1) {
        c->pressure = word[0];
    } else if (command == START || command == START_LOW_POWER) {
        c->busy = NH_NEVER;
        c->running = true;
        c->low_power = command == START_LOW_POWER;
        measure(p, c);
    } else if (command == STOP) {
        halt(c);
        take(p, c, 500);
    } else if (command == PERSIST) {
        for (int i = 0; i < SETTINGS; i++)
            c->stored[i] = c->setting[i];
        take(p, c, 800);
    } else if (command == REINIT || command == FACTORY_RESET) {
        for (int i = 0; i < SETTINGS; i++) {
            c->stored[i] = command == REINIT ? c->stored[i] : SETTING[i].first;
            c->setting[i] = c->stored[i];
        }
        take(p, c, command == REINIT ? 30 : 1200);
    } else {
        if (command == RECALIBRATE)
            nh_fault(p, "command 0x362f recalibrates it, which this model does not do");
        c->doing = (uint16_t)command;
        take(p, c, command == SELF_TEST ? 10000 : command == RECALIBRATE ? 400 : 1);
    }
    update(p, c);
}

/* The time of a command is over: its answer is there. */
static void answer(nh_part *p, chip *c) {
    static const uint16_t SERIAL[3] = {0x0123, 0x4567, 0x89ab}; /* made up */
    bool sets;
    int which = setting(c->doing, &sets);
    if (which >= 0)
        sensirion_put(&c->bus, c->setting[which]);
    for (int i = 0; i < 3 && c->doing == READ && c->ready; i++)
        sensirion_put(&c->bus, c->result[i]);
    for (int i = 0; i < 3 && c->doing == GET_SERIAL; i++)
        sensirion_put(&c->bus, SERIAL[i]);
    if (c->doing == READ)
        c->ready = false;
    if (c->doing == IS_READY)
        sensirion_put(&c->bus, c->ready ? 0x8006 : 0x8000);
    if (c->doing == PRESSURE)
        sensirion_put(&c->bus, c->pressure);
    if (c->doing == GET_VARIANT)
        sensirion_put(&c->bus, 0x0440);
    if (c->doing == SELF_TEST)
        sensirion_put(&c->bus, 0);
    if (c->doing == RECALIBRATE)
        sensirion_put(&c->bus, 0xffff);
    c->doing = 0;
    (void)p;
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    halt(c);
    for (int i = 0; i < SETTINGS; i++)
        c->setting[i] = c->stored[i] = SETTING[i].first;
    c->pressure = 1013;
    c->ppm = air(p);
    c->at = nh_now(p);
    take(p, c, 30);
    update(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->peak <= nh_now(p))
        c->peak = NH_NEVER;
    if (c->next <= nh_now(p)) {
        finish(p, c);
        measure(p, c);
    }
    if (c->busy <= nh_now(p)) {
        c->busy = NH_NEVER;
        answer(p, c);
    }
    update(p, c);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)value;
    if (index == STIM_CO2)
        follow(p, state);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    chip *c = state;
    (void)port;
    return c->busy == NH_NEVER && sensirion_start(p, state, &c->bus, read);
}
static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    return sensirion_write(p, state, &((chip *)state)->bus, byte);
}
static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)p, (void)port;
    return sensirion_next(&((chip *)state)->bus);
}
static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    sensirion_stop(p, state, &((chip *)state)->bus);
}
const nh_model scd40 = {
    .name = "scd40",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
