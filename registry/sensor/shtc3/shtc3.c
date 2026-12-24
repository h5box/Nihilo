/* Sensirion SHTC3, after its datasheet, version 4.
 *
 * Left out: clock stretching, which is told; noise; the larger errors at the ends of the
 * ranges; and how slowly it follows the air. */
#include "model/sensirion/sensirion.h"

enum { SLEEP = 0xb098, WAKE_UP = 0x3517, RESET = 0x805d, GET_ID = 0xefc8 };

/* Bits 11 and 5 to 0 say what it is, the others differ from piece to piece. */
#define IDENTITY 0x0887

/* The commands that measure: normal and low power, temperature or humidity first. */
static const struct {
    uint16_t stretched, plain;
    bool humidity_first, low_power;
} MEASURE[4] = {
    {0x7ca2, 0x7866, false, false},
    {0x5c24, 0x58e0, true, false},
    {0x6458, 0x609c, false, true},
    {0x44de, 0x401a, true, true},
};

#define ASLEEP_AMPS 0.3e-6
#define IDLE_AMPS 45e-6
#define NORMAL_AMPS 430e-6
#define LOW_POWER_AMPS 270e-6

typedef struct chip {
    sensirion bus;
    nh_time busy; /* until then it answers nothing, or NH_NEVER */
    uint8_t how;  /* row of MEASURE + 1 while it measures */
    bool asleep;
} chip;

static void update(nh_part *p, chip *c) {
    double measuring = c->how && MEASURE[c->how - 1].low_power ? LOW_POWER_AMPS : NORMAL_AMPS;
    nh_load(p, PIN_VDD, c->how ? measuring : c->asleep ? ASLEEP_AMPS : IDLE_AMPS);
    nh_wake_at(p, c->busy);
}

/* Busy between a typical and a longest time. */
static void take(nh_part *p, chip *c, double ms, double longest) {
    c->busy = nh_now(p) + (nh_time)((ms + sensirion_knob(p, STIM_SLOWNESS, 0, 1) * (longest - ms)) * NH_MS);
}

static void reset(nh_part *p, chip *c) {
    sensirion_clear(&c->bus);
    c->how = 0;
    c->asleep = false;
    take(p, c, 0.18, 0.24);
}

static void finish(nh_part *p, chip *c) {
    double off = sensirion_knob(p, STIM_DEVIATION, -3, 3);
    unsigned celsius = sensirion_celsius(sensirion_knob(p, STIM_TEMPERATURE, -60, 150) + 0.2 * off, 65536);
    unsigned humidity = sensirion_ticks(sensirion_knob(p, STIM_HUMIDITY, 0, 1) + 0.02 * off, 65536);
    bool first = MEASURE[c->how - 1].humidity_first;
    sensirion_clear(&c->bus);
    sensirion_put(&c->bus, first ? humidity : celsius);
    sensirion_put(&c->bus, first ? celsius : humidity);
    c->how = 0;
}

static int row(unsigned command) {
    for (int i = 0; i < 4; i++)
        if (command == MEASURE[i].stretched || command == MEASURE[i].plain)
            return i;
    return -1;
}

static int sensirion_words(nh_part *p, void *state, unsigned command) {
    const chip *c = state;
    bool known = row(command) >= 0 || command == SLEEP || command == WAKE_UP || command == RESET || command == GET_ID;
    if (known && c->asleep && command != WAKE_UP) {
        nh_note(p, "command 0x%04x while it sleeps, in which it hears only 0x3517", command);
        return SENSIRION_NO;
    }
    return known ? 0 : SENSIRION_NO;
}

static void sensirion_command(nh_part *p, void *state, unsigned command, const uint16_t *word, int words) {
    chip *c = state;
    (void)word, (void)words;
    int how = row(command);
    sensirion_clear(&c->bus);
    if (how >= 0) {
        if (command == MEASURE[how].stretched)
            nh_fault(p, "command 0x%04x holds the clock, which this model does not do", command);
        c->how = (uint8_t)(how + 1);
        if (MEASURE[how].low_power)
            take(p, c, 0.7, 0.8);
        else
            take(p, c, 10.8, 12.1);
    } else if (command == SLEEP) {
        c->asleep = true;
    } else if (command == WAKE_UP && c->asleep) {
        c->asleep = false;
        take(p, c, 0.18, 0.24);
    } else if (command == RESET) {
        reset(p, c);
    } else if (command == GET_ID) {
        sensirion_put(&c->bus, IDENTITY);
    }
    update(p, c);
}

/* ----------------------------------------------------------------- callbacks */

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    reset(p, state);
    update(p, state);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    c->busy = NH_NEVER;
    if (c->how)
        finish(p, c);
    update(p, c);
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
    if (byte != 0x06 || c->busy != NH_NEVER || c->asleep)
        return false;
    reset(p, c);
    update(p, c);
    return true;
}

const nh_model shtc3 = {
    .name = "shtc3",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
    .i2c_general = i2c_general,
};
