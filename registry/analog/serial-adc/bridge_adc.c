/* HX711: a converter for the millivolts of a load cell. Two wires and no command: DOUT goes low
 * when a result is there, 24 pulses at PD_SCK bring it out, and one to three more choose what
 * is measured next. A pulse of more than 60 us switches the chip off.
 *
 * Names that it expects: pins DVDD AVDD INPA INNA INPB INNB PD_SCK DOUT RATE, and a stimulus
 * `offset` in volts at the input, for a gain of 128.
 *
 * Left out: a crystal or a clock at XI, the oscillator inside is always used; the regulator with
 * its transistor at BASE; the drift with temperature; the error of the gain, which nobody states. */
#include "model/filter/filter.h"
#include "nh_model.h"

#include <math.h>

#define BITS 24
#define FULL_SCALE 8388608.0 /* steps for half of AVDD divided by the gain */

/* Typical supply currents. */
#define ANALOG_AMPS 1.4e-3
#define DIGITAL_AMPS 100e-6
#define ANALOG_AMPS_OFF 0.3e-6
#define DIGITAL_AMPS_OFF 0.2e-6

/* Effective noise at the input with a gain of 128, at 10 and at 80 results per second. The data
 * sheet says nothing about the other gains; they get the same. */
#define NOISE_SLOW 50e-9
#define NOISE_FAST 90e-9

#define LOWEST_SUPPLY 2.6
#define MARGIN_LOW 1.2  /* of the inputs above ground */
#define MARGIN_HIGH 1.3 /* and below AVDD */

#define SETTLES 4 /* periods, after power-up, reset and another gain or input */
#define SHORTEST (200 * NH_NS)
#define ANSWER (100 * NH_NS)
#define OFF_AFTER (60 * NH_US)

typedef struct bridge {
    nh_time ready;   /* the next result is there */
    nh_time off;     /* PD_SCK has been high for too long */
    nh_time due;     /* `next` reaches DOUT */
    nh_time changed; /* PD_SCK has done so last */
    uint32_t noise;  /* a shift register */
    int32_t result;
    uint8_t pulses; /* since the result was there */
    uint8_t chosen; /* pulses beyond 24 that chose what is measured now */
    uint8_t next;
    bool asleep, waiting; /* a result is there to be read */
    bool early;           /* PD_SCK rose without one */
    filter filter;
} bridge;

static nh_time period(nh_part *p) {
    return nh_level(p, PIN_RATE) ? NH_S / 80 : NH_S / 10;
}

static void ask(nh_part *p, const bridge *b) {
    nh_time t = b->ready < b->off ? b->ready : b->off;
    nh_wake_at(p, b->due < t ? b->due : t);
}

static void show(nh_part *p, bridge *b, bool high) {
    b->next = high ? NH_HIGH : NH_LOW;
    b->due = nh_now(p) + ANSWER;
}

static void restart(nh_part *p, bridge *b) {
    b->asleep = b->waiting = false;
    b->pulses = 0;
    filter_clear(&b->filter);
    b->chosen = 1; /* channel A, gain 128 */
    b->ready = nh_now(p) + SETTLES * period(p);
    b->off = NH_NEVER;
    nh_load(p, PIN_AVDD, ANALOG_AMPS);
    nh_load(p, PIN_DVDD, DIGITAL_AMPS);
}

/* Evenly distributed between -1 and 1. */
static double even(bridge *b) {
    b->noise ^= b->noise << 13;
    b->noise ^= b->noise >> 17;
    b->noise ^= b->noise << 5;
    return b->noise / 2147483648.0 - 1;
}

/* Its effective value is 1: that of one summand is the root of 1/3. */
static double noise(bridge *b) {
    return even(b) + even(b) + even(b);
}

static int32_t convert(nh_part *p, bridge *b) {
    bool second = b->chosen == 2;
    double gain = second ? 32 : b->chosen == 3 ? 64 : 128, supply = nh_volts(p, PIN_AVDD);
    double plus = nh_volts(p, second ? PIN_INPB : PIN_INPA), minus = nh_volts(p, second ? PIN_INNB : PIN_INNA);
    if (supply < LOWEST_SUPPLY) {
        nh_fault(p, "AVDD is at %.2f V and needs at least 2.6 V: the result means nothing", supply);
        return (int32_t)FULL_SCALE - 1;
    }
    double middle = (plus + minus) / 2;
    if (middle < MARGIN_LOW || middle > supply - MARGIN_HIGH)
        nh_fault(p, "the inputs of channel %c are at %.2f V: the amplifier needs 1.2 V to %.2f V", second ? 'B' : 'A',
                 middle, supply - MARGIN_HIGH);
    double volts = plus - minus + nh_stimulus(p, STIM_OFFSET);
    double spread = nh_level(p, PIN_RATE) ? NOISE_FAST : NOISE_SLOW;
    volts = filter_step(&b->filter, SETTLES, volts) + noise(b) * spread;
    double x = floor(volts * gain / (supply / 2) * FULL_SCALE + 0.5);
    int32_t code = (int32_t)fmin(fmax(x, -FULL_SCALE), FULL_SCALE - 1);
    /* What is below the noise says nothing of the voltage. How many steps that are is taken for a supply of 3 V. */
    return nh_converted_within(p, second ? PIN_INPB : PIN_INPA, code, -(int32_t)FULL_SCALE, (int32_t)FULL_SCALE - 1,
                               spread * gain / 1.5 * FULL_SCALE);
}

static void power(nh_part *p, void *state, bool on) {
    bridge *b = state;
    if (!on)
        return;
    b->noise = 2463534242u;
    b->due = NH_NEVER;
    restart(p, b);
    nh_drive(p, PIN_DOUT, NH_HIGH);
    ask(p, b);
}

/* A period is over. */
static void finish(nh_part *p, bridge *b) {
    if (b->waiting && b->pulses > 0 && b->pulses <= BITS)
        nh_fault(p, "the next result came after %d of 25 to 27 pulses at PD_SCK: both are lost", b->pulses);
    uint8_t choice = b->pulses > BITS ? (uint8_t)(b->pulses - BITS) : b->chosen;
    choice = choice > 3 ? 3 : choice;
    b->pulses = 0;
    if (choice != b->chosen) {
        /* What came in while the amplifier settles is thrown away. */
        b->chosen = choice;
        b->waiting = false;
        filter_clear(&b->filter);
        b->ready = nh_now(p) + SETTLES * period(p);
        nh_drive(p, PIN_DOUT, NH_HIGH);
        return;
    }
    b->result = convert(p, b);
    b->waiting = true;
    b->ready = nh_now(p) + period(p);
    b->due = NH_NEVER;
    nh_drive(p, PIN_DOUT, NH_LOW);
}

static void wake(nh_part *p, void *state) {
    bridge *b = state;
    nh_time now = nh_now(p);
    if (b->due <= now) {
        b->due = NH_NEVER;
        nh_drive(p, PIN_DOUT, (nh_out)b->next);
    }
    if (b->off <= now) {
        b->asleep = true;
        b->waiting = false;
        b->ready = b->off = b->due = NH_NEVER;
        nh_drive(p, PIN_DOUT, NH_HIGH);
        nh_load(p, PIN_AVDD, ANALOG_AMPS_OFF);
        nh_load(p, PIN_DVDD, DIGITAL_AMPS_OFF);
    }
    if (b->ready <= now)
        finish(p, b);
    ask(p, b);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    bridge *b = state;
    if (pin != PIN_PD_SCK)
        return;
    nh_time now = nh_now(p), lasted = now - b->changed;
    if (b->pulses > 0 && lasted < SHORTEST)
        nh_fault(p, "PD_SCK was %s for %.0f ns and needs 200 ns", high ? "low" : "high", (double)lasted / 1e3);
    b->changed = now;
    b->off = high ? now + OFF_AFTER : NH_NEVER;
    if (!high) {
        /* Going to sleep is allowed at any time, and only now it is certain that nobody meant that. */
        if (b->asleep)
            restart(p, b);
        else if (b->early)
            nh_fault(p, "a pulse at PD_SCK while DOUT is high: no result is there yet");
        else if (b->pulses == BITS + 4)
            nh_fault(p, "more than 27 pulses at PD_SCK for one result");
        b->early = false;
    } else if (!b->waiting) {
        b->early = true;
    } else {
        if (b->pulses <= BITS + 4)
            b->pulses++;
        if (b->pulses < BITS + 4)
            show(p, b, b->pulses > BITS || ((uint32_t)b->result >> (BITS - b->pulses) & 1));
    }
    ask(p, b);
}

const nh_model bridge_adc = {
    .name = "bridge-adc",
    .state_size = sizeof(bridge),
    .power = power,
    .wake = wake,
    .edge = edge,
};
