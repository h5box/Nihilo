/* Converters that are asked over SPI: a start bit and the choice of a channel go in at DIN, a low
 * bit and the result come out at DOUT, the most significant bit first. MCP3004, MCP3008 and
 * their relatives with 12 bits work like that.
 *
 * Names that it expects: pins VDD VREF CS CLK DIN DOUT and CH0 to CH7, as many as there are;
 * stimuli `offset` and `gain`, how one piece differs from the ideal one, in steps of the result;
 * columns of the catalog `bits` (of the result), `fastest_5v` and `fastest_2v7` (the clock), `late_5v` and
 * `late_2v7` (from the falling edge of the clock to a valid bit, limits), `apart` (how long CS is high between two
 * conversions, at least), and the typical supply currents `awake_5v`, `awake_2v7` and `asleep`.
 *
 * Left out: that a source of more than about 1 kohm does not fill the sampling capacitor of
 * 20 pF in the 1.5 clocks that it is connected; the noise; the curve of the nonlinearity. */
#include "nh_model.h"

#include <math.h>

#define SELECT_BITS 4 /* single-ended or differential, D2, D1, D0 */

/* What flows into the reference while it is awake, typically. */
#define REFERENCE_AMPS 100e-6
#define RELEASE (100 * NH_NS)
/* So long the sampling capacitor keeps its charge at 85 C. */
#define KEEPS (1200 * NH_US)
/* How far IN- may be from ground. */
#define NEGATIVE_INPUT 0.1
#define LOWEST_REFERENCE 0.25

static const int channels[] = {
    PIN_CH0,
#ifdef PIN_CH1
    PIN_CH1,
#endif
#ifdef PIN_CH2
    PIN_CH2, PIN_CH3,
#endif
#ifdef PIN_CH4
    PIN_CH4, PIN_CH5, PIN_CH6, PIN_CH7,
#endif
};
#define CHANNELS ((int)(sizeof channels / sizeof *channels))

typedef enum {
    ASLEEP,  /* CS is high, or was low from the beginning */
    WAITING, /* for the start bit */
    CHOOSING,
    ANSWERING,
} phase;

typedef struct adc {
    nh_time deselected, rose, sampled, due;
    uint32_t result;
    uint8_t phase, chosen, count, next; /* `next` nh_out reaches DOUT at `due` */
    bool ever_rose, slow_told;
} adc;

static double between(double volts, double at_2v7, double at_5v) {
    double share = (volts - 2.7) / (5.0 - 2.7);
    share = share < 0 ? 0 : share > 1 ? 1 : share;
    return at_2v7 + (at_5v - at_2v7) * share;
}

static void show(nh_part *p, adc *a, nh_out out, nh_time after) {
    a->next = (uint8_t)out;
    a->due = nh_now(p) + after;
    nh_wake_at(p, a->due);
}

static void sleep(nh_part *p, adc *a) {
    a->phase = ASLEEP;
    nh_load(p, PIN_VDD, nh_param(p, PARAM_ASLEEP));
    nh_load(p, PIN_VREF, 0);
}

static uint32_t convert(nh_part *p, uint8_t chosen) {
    double steps = ldexp(1, (int)nh_param(p, PARAM_BITS)), reference = nh_volts(p, PIN_VREF);
    int which = chosen & 7;
    double plus, minus = 0;
    if (chosen & 8) {
        which %= CHANNELS;
        plus = nh_volts(p, channels[which]);
    } else {
        /* The first of a pair is positive if D0 is 0. */
        which %= CHANNELS;
        plus = nh_volts(p, channels[which]);
        minus = nh_volts(p, channels[which ^ 1]);
        if (fabs(minus) > NEGATIVE_INPUT)
            nh_fault(p, "CH%d is the negative input and at %.2f V: it has to stay within 0.1 V of ground", which ^ 1,
                     minus);
    }
    if (reference < LOWEST_REFERENCE) {
        nh_fault(p, "VREF is at %.2f V and needs at least 0.25 V: the result means nothing", reference);
        return (uint32_t)steps - 1;
    }
    double x = (plus - minus) / reference * steps;
    x += nh_stimulus(p, STIM_OFFSET) + nh_stimulus(p, STIM_GAIN) * x / steps;
    return nh_converted(p, channels[which],
                        x <= 0           ? 0
                        : x >= steps - 1 ? (uint32_t)steps - 1
                                         : (uint32_t)x,
                        (uint32_t)steps - 1);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        sleep(p, state);
}

static void wake(nh_part *p, void *state) {
    const adc *a = state;
    nh_drive(p, PIN_DOUT, (nh_out)a->next);
}

static void selected(nh_part *p, adc *a, bool rises) {
    if (rises) {
        a->deselected = nh_now(p);
        sleep(p, a);
        show(p, a, NH_Z, RELEASE);
        return;
    }
    double high = (double)(nh_now(p) - a->deselected) / (double)NH_S, apart = nh_param(p, PARAM_APART);
    if (a->deselected && high < apart * (1 - 1e-9))
        nh_fault(p, "CS was high for %.0f ns between two conversions and needs %.0f ns", high * 1e9, apart * 1e9);
    a->phase = WAITING;
    a->ever_rose = false;
    nh_load(p, PIN_VDD, between(nh_volts(p, PIN_VDD), nh_param(p, PARAM_AWAKE_2V7), nh_param(p, PARAM_AWAKE_5V)));
    nh_load(p, PIN_VREF, REFERENCE_AMPS);
}

static void rising(nh_part *p, adc *a) {
    double volts = nh_volts(p, PIN_VDD),
           fastest = between(volts, nh_param(p, PARAM_FASTEST_2V7), nh_param(p, PARAM_FASTEST_5V));
    nh_time period = nh_now(p) - a->rose;
    if (a->ever_rose && (double)period * fastest * 1.05 < 1e12)
        nh_fault(p, "CLK runs at %.2f MHz: at %.1f V the limit is %.2f MHz", 1e6 / (double)period, volts,
                 fastest / 1e6);
    a->rose = nh_now(p);
    a->ever_rose = true;
    bool in = nh_level(p, PIN_DIN);
    if (a->phase == WAITING && in) {
        a->phase = CHOOSING;
        a->chosen = a->count = 0;
    } else if (a->phase == CHOOSING) {
        a->chosen = (uint8_t)(a->chosen << 1 | in);
        if (++a->count == SELECT_BITS) {
            a->phase = ANSWERING;
            a->count = 0;
        }
    }
}

/* The clock in which D0 comes and the next one sample the input. Then come a low bit, the
 * result, the result once more from its second bit upwards, and zeros. */
static void falling(nh_part *p, adc *a) {
    if (a->phase != ANSWERING)
        return;
    int bits = (int)nh_param(p, PARAM_BITS), n = a->count - 2; /* 0 is the first bit of the result */
    nh_time delay =
        (nh_time)(between(nh_volts(p, PIN_VDD), nh_param(p, PARAM_LATE_2V7), nh_param(p, PARAM_LATE_5V)) * 1e12);
    if (n < 2 * bits)
        a->count++;
    if (n == -2)
        return;
    if (n == -1) {
        a->result = convert(p, a->chosen);
        a->sampled = nh_now(p);
    }
    if (n == bits - 1 && nh_now(p) - a->sampled > KEEPS && !a->slow_told) {
        a->slow_told = true;
        nh_fault(p, "reading the result took %.1f ms: after 1.2 ms the sampled voltage has leaked away",
                 (double)(nh_now(p) - a->sampled) / 1e9);
    }
    int bit = n < 0 ? -1 : n < bits ? bits - 1 - n : n - bits + 1;
    bool high = bit >= 0 && bit < bits && (a->result >> bit & 1);
    show(p, a, high ? NH_HIGH : NH_LOW, delay);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    adc *a = state;
    if (pin == PIN_CS) {
        selected(p, a, high);
    } else if (pin == PIN_CLK && a->phase != ASLEEP) {
        if (high)
            rising(p, a);
        else
            falling(p, a);
    }
}

const nh_model serial_adc = {
    .name = "serial-adc",
    .state_size = sizeof(adc),
    .power = power,
    .wake = wake,
    .edge = edge,
};
