/* Chipsea CS1237 after its datasheet, revision 1.1 of 17 October 2014. Two wires: DRDY/DOUT goes
 * low when a result is there, 24 pulses bring it out, and 46 also carry the register.
 *
 * Estimates, because the datasheet is silent: the noise at other gains and rates than 128 and 10 a
 * second (the same share of the range, and growing with the root of the rate), the count of the
 * temperature sensor (it tells only that it follows the absolute temperature), and that the chip
 * takes what the controller writes when SCLK falls. */
#include "model/filter/filter.h"
#include "nh_model.h"
#include "noise.h"
#include <math.h>

#define FULL 8388608.0
#define ANALOG_SETTLES (2 * NH_MS)
#define ANSWER (455 * NH_NS)
#define NARROWEST (455 * NH_NS)
#define OFF_AFTER (100 * NH_US)
#define REFRESH (26130 * NH_NS)
#define KELVIN 10000 /* counts for one, an estimate */

enum { WRITE = 0x65, READ = 0x56 };

typedef struct cs1237 {
    uint8_t config, word; /* what comes in */
    uint8_t pulses;
    bool waiting, asleep, updated, writing, reading, told;
    int32_t result;
    int next;                               /* level that reaches the pin at `due` */
    nh_time done, blank, due, changed, off; /* `blank`: DOUT goes high before a new result */
    uint64_t dice;
    filter filter;
} cs1237;

static int speed(const cs1237 *c) {
    return c->config >> 4 & 3;
}

static nh_time period(const cs1237 *c) {
    static const int RATE[4] = {10, 40, 640, 1280};
    return NH_S / RATE[speed(c)];
}

static void ask(nh_part *p, const cs1237 *c) {
    nh_time t = c->done;
    const nh_time all[3] = {c->blank, c->due, c->off};
    for (int i = 0; i < 3; i++)
        t = all[i] < t ? all[i] : t;
    nh_wake_at(p, t);
}

static void show(nh_part *p, cs1237 *c, int level) {
    c->next = level;
    c->due = nh_now(p) + ANSWER;
}

/* Results until a step is all there. */
static int settles(const cs1237 *c) {
    return speed(c) > 1 ? 4 : 3;
}

/* The first result comes after so many whole periods. */
static void settle(nh_part *p, cs1237 *c, nh_time more) {
    c->waiting = false;
    c->pulses = 0;
    c->done = nh_now(p) + more + settles(c) * period(c);
    filter_clear(&c->filter);
    c->blank = NH_NEVER;
    nh_drive(p, PIN_DRDY_DOUT, NH_HIGH);
    c->due = NH_NEVER;
}

static void supply(nh_part *p, const cs1237 *c) {
    bool strong = c->config & 8;
    double at5 = strong ? 2.34e-3 : 1.57e-3, at3 = strong ? 2.11e-3 : 1.26e-3;
    double share = (nh_volts(p, PIN_VDD) - 3.3) / 1.7;
    nh_load(p, PIN_VDD, c->asleep ? 0.1e-6 : at3 + share * (at5 - at3));
    nh_tune(p, ELEM_REFERENCE_CLOSED, !c->asleep && !(c->config & 0x40));
}

static int32_t convert(nh_part *p, cs1237 *c) {
    static const int GAIN[4] = {1, 2, 64, 128};
    int choice = c->config >> 2 & 3, channel = c->config & 3, gain = GAIN[choice];
    double volts = nh_volts(p, PIN_VDD), reference = nh_volts(p, PIN_REFIN);
    if (channel == 2) {
        if (choice)
            nh_fault(p, "the temperature is measured with a gain of 1, and it is %d", gain);
        return (int32_t)lrint((nh_stimulus(p, STIM_TEMPERATURE) + 273.15) * KELVIN);
    }
    if (reference < 1.5 || reference > volts + 0.1)
        nh_fault(p, "REFIN is at %.2f V: it has to be between 1.5 V and VDD", reference);
    if (reference < 0.1)
        return 0;
    double plus = nh_volts(p, PIN_AINP), minus = nh_volts(p, PIN_AINN);
    double margin = choice > 1 ? 0.75 : -0.1;
    if (channel == 3)
        plus = minus = 0;
    else if (fmin(plus, minus) < margin || fmax(plus, minus) > volts - margin)
        nh_fault(p, "the inputs are at %.2f V and %.2f V: with this gain they have to be between %.2f V and %.2f V",
                 plus, minus, margin, volts - margin);
    /* 180 nV from peak to peak are 6.6 times the spread. */
    double spread = 180e-9 / 6.6 * 128 / gain * sqrt((double)NH_S / 10 / (double)period(c));
    double seen = (plus - minus) * (1 + 0.005 * nh_stimulus(p, STIM_GAIN_ERROR)) + 1.4e-6 * nh_stimulus(p, STIM_OFFSET);
    seen = filter_step(&c->filter, settles(c), seen) + spread * noise(&c->dice) * nh_stimulus(p, STIM_NOISE);
    double x = floor(seen * gain / (reference / 2) * (FULL - 1) + 0.5);
    int32_t told = (int32_t)fmin(fmax(x, -FULL), FULL - 1);
    /* What is below the noise says nothing of the voltage. How many counts that are is taken for a reference of 3 V. */
    double counts = fmax(spread * gain / 1.5 * FULL, 1);
    uint32_t code = (uint32_t)((told + FULL) / counts);
    int beside = (int)(nh_converted(p, PIN_AINP, code, (uint32_t)(2 * FULL / counts)) - code);
    return (int32_t)fmin(fmax(told + beside * counts, -FULL), FULL - 1);
}

static void finish(nh_part *p, cs1237 *c) {
    double amps = fabs(nh_amps(p, ELEMENT_REFERENCE));
    if (amps + 2.34e-3 > 10e-3)
        nh_fault(p, "REFOUT gives %.1f mA: with its own the chip may take 10 mA from VDD", 1e3 * amps);
    double vdd = nh_volts(p, PIN_VDD);
    if (vdd > 3.6 && vdd < 4.5)
        nh_fault(p, "%.2f V at VDD are between its two ranges, 3 V to 3.6 V and 4.5 V to 5.5 V", vdd);
    if (c->pulses > 0 && c->pulses < 24)
        nh_fault(p, "the next result came after %d of 24 pulses at SCLK: both are lost", c->pulses);
    c->result = convert(p, c);
    c->pulses = 0;
    c->waiting = true;
    c->writing = c->reading = false;
    c->due = NH_NEVER;
    nh_drive(p, PIN_DRDY_DOUT, NH_LOW);
    c->done += period(c);
    c->blank = c->done - REFRESH;
}

static void rise(nh_part *p, cs1237 *c) {
    if (!c->waiting) {
        if (!c->told)
            nh_note(p, "SCLK rises without a result: a pulse of 100 us switches it off, a shorter one is lost");
        c->told = true;
        return;
    }
    int n = ++c->pulses;
    if (n <= 24)
        show(p, c, c->result >> (24 - n) & 1 ? NH_HIGH : NH_LOW);
    else if (n == 25)
        show(p, c, c->updated ? NH_HIGH : NH_LOW);
    else if (n == 26)
        show(p, c, NH_LOW);
    else if (n == 27)
        show(p, c, NH_HIGH);
    else if (n == 29)
        show(p, c, NH_Z);
    else if (n == 37 && c->word == READ)
        c->reading = true;
    else if (n >= 38 && n <= 45 && c->reading)
        show(p, c, c->config >> (45 - n) & 1 ? NH_HIGH : NH_LOW);
    else if (n == 46)
        show(p, c, NH_HIGH);
}

static void fall(nh_part *p, cs1237 *c) {
    int n = c->pulses;
    if (n == 29)
        c->word = 0;
    if (n >= 30 && n <= 36)
        c->word = (uint8_t)(c->word << 1 | nh_level(p, PIN_DRDY_DOUT));
    if (n == 36) {
        c->writing = c->word == WRITE;
        if (c->word != WRITE && c->word != READ)
            nh_fault(p, "0x%02x is no command: 0x65 writes the register and 0x56 reads it", c->word);
    }
    if (n >= 38 && n <= 45 && c->writing)
        c->word = (uint8_t)(c->word << 1 | nh_level(p, PIN_DRDY_DOUT));
    if (n != 46)
        return;
    c->updated = c->writing;
    c->waiting = false;
    if (c->writing) {
        uint8_t changed = c->word ^ c->config;
        c->config = c->word;
        if (c->config & 0x80 || (c->config & 3) == 1)
            nh_fault(p, "0x%02x in the register: bit 7 and channel 1 are reserved", c->config);
        if (changed & 0x3f)
            settle(p, c, changed & 3 ? ANALOG_SETTLES : 800 * NH_NS);
        supply(p, c);
    }
}

static void power(nh_part *p, void *state, bool on) {
    cs1237 *c = state;
    if (!on)
        return;
    uint64_t dice = c->dice;
    *c = (cs1237){.config = 0x0c, .dice = dice, .off = NH_NEVER, .due = NH_NEVER, .changed = nh_now(p)};
    settle(p, c, ANALOG_SETTLES);
    supply(p, c);
    ask(p, c);
}

static void wake(nh_part *p, void *state) {
    cs1237 *c = state;
    nh_time now = nh_now(p);
    if (now >= c->off) {
        c->off = c->done = c->blank = c->due = NH_NEVER;
        c->asleep = true;
        c->waiting = false;
        nh_drive(p, PIN_DRDY_DOUT, NH_HIGH);
        supply(p, c);
    }
    if (now >= c->due) {
        nh_drive(p, PIN_DRDY_DOUT, (nh_out)c->next);
        c->due = NH_NEVER;
    }
    if (now >= c->blank) {
        if (!c->pulses || c->pulses >= 24) {
            c->waiting = false;
            nh_drive(p, PIN_DRDY_DOUT, NH_HIGH);
        }
        c->blank = NH_NEVER;
    }
    if (now >= c->done)
        finish(p, c);
    ask(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    cs1237 *c = state;
    if (pin != PIN_SCLK)
        return;
    nh_time now = nh_now(p);
    if (now - c->changed < NARROWEST)
        nh_fault(p, "SCLK stays %s for %d ns, and 455 ns are the least", high ? "low" : "high",
                 (int)((now - c->changed) / NH_NS));
    c->changed = now;
    c->off = high ? now + OFF_AFTER : NH_NEVER;
    if (c->asleep && !high) {
        c->asleep = false;
        settle(p, c, ANALOG_SETTLES);
        supply(p, c);
    } else if (!c->asleep && high) {
        rise(p, c);
    } else if (!c->asleep) {
        fall(p, c);
    }
    ask(p, c);
}

const nh_model cs1237_model = {
    .name = "cs1237", .state_size = sizeof(cs1237), .power = power, .wake = wake, .edge = edge};
