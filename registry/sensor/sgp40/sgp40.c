/* Sensirion SGP40, after its datasheet, version 1.2.
 *
 * The signal falls by 870 with each doubling of the ethanol in the air. Not in the sheet, and
 * an estimate: that it is 30000 at 0.5 ppm, that it follows the air with 5 s, that it still
 * comes near the end of the range below 0.3 ppm, and how wrong the first value is.
 * Left out: noise, the drift of the first hour, and that humidity changes the signal; what
 * firmware sends to compensate that is taken and changes nothing. */
#include "model/sensirion/sensirion.h"
#include "nh_math.h"

#include <math.h>

enum { MEASURE = 0x260f, SELF_TEST = 0x280e, HEATER_OFF = 0x3615, GET_SERIAL = 0x3682 };

#define IDLE_AMPS 34e-6
#define TICKS_PER_DOUBLING 870
#define TICKS_AT_HALF_PPM 30000
#define COLD_TICKS 3000
#define TIME_CONSTANT 5.0
#define SURGE (5 * NH_MS)

typedef struct chip {
    sensirion bus;
    nh_time busy, surge; /* ends, or NH_NEVER */
    uint16_t doing;      /* a command */
    bool heated, cold;   /* the plate is on, and has not given a value yet */
    double octaves;      /* that the sensor feels, over 0.5 ppm */
    nh_time at;
} chip;

static double octaves(nh_part *p) {
    return nh_log2(sensirion_knob(p, STIM_VOC, 0.05, 1000) / 0.5);
}

/* What it has felt until now follows the air. */
static void follow(nh_part *p, chip *c) {
    double seconds = (double)(nh_now(p) - c->at) / NH_S;
    c->octaves += (octaves(p) - c->octaves) * (1 - nh_exp(-seconds / TIME_CONSTANT));
    c->at = nh_now(p);
}

static void update(nh_part *p, chip *c) {
    /* 3.5 mA at 1.8 V and 2.6 mA at 3.3 V, and a fifth more in the first 5 ms. */
    double amps = 3.5e-3 - (nh_volts(p, PIN_VDD) - 1.8) * 0.6e-3;
    bool hot = c->heated || c->doing == SELF_TEST;
    nh_load(p, PIN_VDD, IDLE_AMPS);
    nh_load(p, PIN_VDDH, hot ? amps * (c->surge != NH_NEVER ? 1.2 : 1) : 0);
    nh_wake_at(p, c->busy < c->surge ? c->busy : c->surge);
}

/* Busy between a typical and a longest time. */
static void take(nh_part *p, chip *c, double ms, double longest) {
    c->busy = nh_now(p) + (nh_time)((ms + sensirion_knob(p, STIM_SLOWNESS, 0, 1) * (longest - ms)) * NH_MS);
}

static void reset(nh_part *p, chip *c) {
    sensirion_clear(&c->bus);
    c->heated = false;
    c->doing = 0;
    c->surge = NH_NEVER;
    take(p, c, 0.4, 0.6);
}

static int sensirion_words(nh_part *p, void *state, unsigned command) {
    (void)p, (void)state;
    return command == MEASURE                                                       ? 2
           : command == SELF_TEST || command == HEATER_OFF || command == GET_SERIAL ? 0
                                                                                    : SENSIRION_NO;
}

static void sensirion_command(nh_part *p, void *state, unsigned command, const uint16_t *word, int words) {
    chip *c = state;
    (void)word;
    if (command == MEASURE && words != 2) {
        if (words >= 0)
            nh_note(p, "0x260f without humidity and temperature behind it, which is ignored");
        return;
    }
    sensirion_clear(&c->bus);
    c->doing = (uint16_t)command;
    if (command == MEASURE) {
        if (!c->heated) {
            c->cold = true;
            c->surge = nh_now(p) + SURGE;
        }
        c->heated = true;
        take(p, c, 25, 30);
    } else if (command == SELF_TEST) {
        take(p, c, 300, 320);
    } else {
        take(p, c, 0.1, 1);
        c->heated = c->heated && command != HEATER_OFF;
    }
    update(p, c);
}

static void finish(nh_part *p, chip *c) {
    if (c->doing == MEASURE) {
        follow(p, c);
        /* One sensor differs from another: 15 % of the index, taken as 15 % of an octave. */
        double ticks =
            TICKS_AT_HALF_PPM - TICKS_PER_DOUBLING * (c->octaves + 0.15 * sensirion_knob(p, STIM_DEVIATION, -3, 3));
        sensirion_put(&c->bus, (unsigned)(ticks - (c->cold ? COLD_TICKS : 0)));
        c->cold = false;
    } else if (c->doing == SELF_TEST) {
        sensirion_put(&c->bus, 0xd400);
    } else if (c->doing == GET_SERIAL) {
        static const uint16_t SERIAL[3] = {0x0000, 0x0123, 0x4567}; /* made up */
        for (int i = 0; i < 3; i++)
            sensirion_put(&c->bus, SERIAL[i]);
    }
    c->doing = 0;
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    c->octaves = octaves(p);
    c->at = nh_now(p);
    reset(p, c);
    update(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->surge <= nh_now(p))
        c->surge = NH_NEVER;
    if (c->busy <= nh_now(p)) {
        c->busy = NH_NEVER;
        finish(p, c);
    }
    update(p, c);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)value;
    if (index == STIM_VOC)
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
static bool i2c_general(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (byte != 0x06 || c->busy != NH_NEVER)
        return false;
    reset(p, c);
    update(p, c);
    return true;
}

const nh_model sgp40 = {
    .name = "sgp40",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
    .i2c_general = i2c_general,
};
