/* Control of the TPS54560B and the TPS54360B: 100 kHz to 2.5 MHz set by a resistor, peak current mode with the network
 * outside, diode outside. The file that reads this defines the four numbers in which they differ. */
#define CONVERTER_COMP PIN_COMP
#define CONVERTER_DIODE 0.4
#include "model/converter/converter.h"
#include "nh_math.h"

/* Behind the pin, and 0.5 V: see `timer`. */
#define RT_VOLTS 0.5
#define RT_OHMS 1e3
#define SLOWEST 100e3
#define FASTEST 2.5e6

typedef struct chip {
    converter_state control;
    double full, hertz; /* what the resistor says, and what it is */
    int slower;         /* so many times; 0: not known yet */
} chip;

static converter_numbers numbers(const chip *c) {
    return (converter_numbers){
        .hertz = c->hertz,
        .every = 1,
        .volts = 0.8,
        .henries = 8.2e-6,
        .most = SERIES_MOST,
        .rise = 1280 / c->full, /* 1024 periods from 10 to 90 % */
        .too_much = 1.09,
        .enough = 1.06,
        .shortest = 135e-9,
        .widest = 0.97,
        .quiet = 146e-6,
        .off = 2e-6,
        .transition = SERIES_TRANSITION,
        .charge = 3e-9,
        .high = 0.092,
        .low = 0.020,
        .charge_of_node = true,
        .pull = 2.33e6,
        .pull_more = 0.61e6,
        .amplifier = 10000,
        .amplifier_ohms = 28.6e6,
        .hurry = 86e-3, /* 30 uA */
        .comp_low = 0.6,
        .comp_none = SERIES_NONE,
        .comp_amps = SERIES_AMPS,
    };
}

/* Equation 8. */
static double resistor_says(nh_part *p) {
    double at = nh_volts(p, PIN_RT_CLK);
    if (at < 1e-3 || at > 0.999 * RT_VOLTS)
        return at < 1e-3 ? FASTEST : SLOWEST;
    double kohm = RT_OHMS * at / (RT_VOLTS - at) / 1e3;
    return converter_between(1e3 * 92417 * nh_exp(-0.991 * nh_log(kohm)), SLOWEST, FASTEST);
}

/* Slower while the output is too low, so that the coil can lose what it got. */
static bool time_pulses(nh_part *p, chip *c) {
    int slower = converter_slower(nh_volts(p, PIN_FB) / 0.8, c->slower);
    if (slower == c->slower || c->control.first)
        return false;
    c->slower = slower;
    c->hertz = c->full / slower;
    converter_numbers k = numbers(c);
    converter_paces(p, &k, &c->control);
    return true;
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (on) {
        c->full = c->hertz = 500e3; /* RT/CLK has no voltage yet */
        c->slower = 0;
    }
    converter_numbers k = numbers(c);
    converter_power(p, &k, &c->control, on);
}
static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->control.back == 0)
        c->full = resistor_says(p);
    if (!c->control.half && time_pulses(p, c))
        return;
    converter_numbers k = numbers(c);
    converter_wake(p, &k, &c->control);
}
static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    converter_numbers k = numbers(c);
    converter_edge(p, &k, &c->control, pin, high);
}
