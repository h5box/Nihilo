/* TI DRV5055A3, datasheet SBAS640C of June 2026: a voltage in proportion to the field, around half
 * the supply. In neither of the two ranges of the supply it promises nothing. */
#include "nh_model.h"
#include <math.h>

#define STARTS (175 * NH_US)
#define DELAY (10 * NH_US)
/* Behind the 10 ohm of the output a net without a capacitor is there at once; one of more than 2 nF is not. */
#define SETTLED (50 * NH_NS)

typedef struct hall {
    bool runs, told, looks;
    double level;
} hall;

static void go_on(nh_part *p, hall *h) {
    if (!h->runs)
        return;
    double vcc = nh_volts(p, PIN_VCC);
    bool five = vcc > 4.1;
    if ((five ? vcc < 4.5 : vcc > 3.63) && !h->told) {
        nh_fault(p, "%.2f V at VCC are between its two ranges, 3 V to 3.63 V and 4.5 V to 5.5 V", vcc);
        h->told = true;
    }
    double gain = nh_stimulus(p, STIM_GAIN_ERROR), rest = nh_stimulus(p, STIM_REST_ERROR);
    double sense = five ? 25e-3 * vcc / 5 : 15e-3 * vcc / 3.3; /* V/mT */
    sense *= (1 + 0.05 * gain) * (1 + 0.0012 * (nh_stimulus(p, STIM_TEMPERATURE) - 25));
    double out = vcc / 2 + rest * (five ? 0.07 : 0.06) + sense * nh_stimulus(p, STIM_FIELD);
    h->level = fmin(fmax(out, 0), vcc);
    nh_tune(p, ELEM_LEVEL_VOLTS, h->level);
    nh_wake_at(p, nh_now(p) + 100 * NH_US);
}

static void power(nh_part *p, void *state, bool on) {
    hall *h = state;
    h->runs = false;
    nh_tune(p, ELEM_LEVEL_VOLTS, 0);
    if (!on)
        return;
    h->looks = false;
    nh_load(p, PIN_VCC, nh_volts(p, PIN_VCC) > 4.1 ? 3e-3 : 2e-3);
    nh_wake_at(p, nh_now(p) + STARTS);
}

static void wake(nh_part *p, void *state) {
    hall *h = state;
    bool first = !h->runs;
    if (h->looks && fabs(nh_volts(p, PIN_OUT) - h->level) > 0.1 * h->level)
        nh_fault(p, "a capacitor straight at OUT can make it oscillate: the datasheet wants a resistor between them");
    h->looks = first;
    h->runs = true;
    go_on(p, h);
    if (first)
        nh_wake_at(p, nh_now(p) + SETTLED);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    hall *h = state;
    (void)index, (void)value;
    if (h->runs)
        nh_wake_at(p, nh_now(p) + DELAY);
}

const nh_model drv5055_model = {
    .name = "drv5055", .state_size = sizeof(hall), .power = power, .wake = wake, .stimulus = stimulus};
