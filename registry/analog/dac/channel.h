/* The output of a converter from I2C to volts: a code of 12 bits, a reference, a gain of 1 or 2, and
 * three resistors to ground for when it is off. The files of the chips include this one.
 *
 * The code and what goes with it outlast the supply in the EEPROM of the chip: the part has no
 * `supply` in its `behavior`, so the model runs all the time and looks at the voltage itself.
 *
 * An amplifier takes its current from the supply and never gets above it, not even while the supply
 * goes away. That is what the element of a regulator does; here it follows the code. What it sinks
 * runs through a diode of next to no voltage into a source at the same voltage.
 *
 * Left out: the 6 us until the output is there, errors of offset and scale, and the 1 V/ms that the
 * supply has to rise with at least. */
#include "nh_model.h"

#define AWAKE 2.0 /* V, power-on reset, typical */
#define LOOK (200 * NH_US)
#define FULL 4096
#define ASTRAY 0.05  /* V: at 24 mA its resistance makes half of that */
#define RAISED 0.027 /* V: what 24 mA into the output make of its diode and 1 ohm */

typedef struct setting {
    uint16_t code;
    uint8_t off; /* 0: on, 1: 1 kohm, 2: 100 kohm, 3: 500 kohm */
    bool internal, twice;
} setting;

typedef struct channel {
    int pin, volts, floor, sink, ground; /* the parameters of its elements */
} channel;

/* What came of the last looks at an output. */
typedef struct watch {
    uint8_t high, much;
} watch;

static double target(const setting *s, double supply) {
    double v = s->internal ? 2.048 * (s->twice ? 2 : 1) : supply;
    v = v * s->code / FULL;
    return v < supply ? v : supply;
}

/* `supply` is 0 while the chip is off: the pin floats. */
static void show(nh_part *p, const channel *c, const setting *s, double supply) {
    static const double GROUND[4] = {1e9, 1e3, 100e3, 500e3};
    bool on = supply > 0 && !s->off;
    nh_tune(p, c->volts, on ? target(s, supply) : 0);
    nh_tune(p, c->floor, on ? target(s, supply) : 0);
    nh_tune(p, c->sink, on ? 1 : 1e9);
    nh_tune(p, c->ground, supply > 0 ? GROUND[s->off] : GROUND[0]);
}

/* Two looks in a row, for a change of the code or the supply takes its time. */
static void observe(nh_part *p, const channel *c, const setting *s, double supply, watch *w) {
    bool on = supply > 0 && !s->off;
    double off = on ? nh_volts(p, c->pin) - target(s, supply) : 0;
    bool high = off > RAISED, much = off < -ASTRAY;
    w->high = high ? (uint8_t)(w->high + (w->high < 3)) : 0;
    w->much = much ? (uint8_t)(w->much + (w->much < 3)) : 0;
    if (w->high == 2)
        nh_fault(p, "an output takes all it can, 24 mA, and is still held above what the code says");
    if (w->much == 2)
        nh_fault(p, "an output gives all it can, 24 mA: its voltage is lower than the code says");
}

static double supply_of(nh_part *p) {
    double v = nh_volts(p, PIN_VDD);
    return v >= AWAKE ? v : 0;
}

/* A change that shows: more than 0.1 mV, or on and off. */
static bool differs(double a, double b) {
    double by = a - b;
    return by > 1e-4 || by < -1e-4;
}

/* A write to the EEPROM: when it is over, or 0. */
typedef struct burning {
    nh_time until;
    bool told;
} burning;

static void burn(nh_part *p, burning *b) {
    b->until = nh_now(p) + (nh_time)(nh_param(p, PARAM_WRITE_TIME) * 1e12 + 0.5);
}
