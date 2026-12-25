/* TI LMR38020SDDAR: 4.2..80 V, 2 A, RT-programmable 200..2200 kHz, PFM, hiccup. Typical values of SNVSC40E. */
#define CONVERTER_GOOD PIN_PG
#include "model/converter/converter.h"
#include <math.h>

static const converter_numbers NUMBERS = {
    .hertz = 400e3,
    .every = 1,
    .volts = 1.0,
    .gain = 60,
    .lag = 60e-6,
    .henries = 18e-6,
    .most = 3.2,
    .most_after = 2.3,
    .least = 0.25,
    .pulses = 1,
    .rise = 4e-3,
    .patience = 200e-6,
    .lost = 0.4,
    .grace = 18e-3,
    .rest = 76e-3,
    .shortest = 80e-9,
    .widest = 0.97,
    .good = {0.92, 0.942, 1.098, 1.12},
    .quiet = 40e-6,
    .off = 3e-6,
    .transition = 20e-9, /* Estimate for 80 V switching edges */
    .charge = 10e-9,     /* Estimate for internal gate charge per period */
    .high = 0.303,
    .low = 0.133,
};

#define RT_SENSE_OHMS 100e3
#define FSW_MIN 200e3
#define FSW_MAX 2200e3

typedef struct {
    converter_state control;
    double hertz;
} lmr38020_state;

static converter_numbers make_numbers(const lmr38020_state *c) {
    converter_numbers k = NUMBERS;
    k.hertz = c->hertz;
    return k;
}

/* Sec. 8.3.4: RT(kohm) = 30970 * fSW(kHz)^(-1.027) -> fSW(kHz) = (30970 / RT(kohm))^(1/1.027). */
static void update_rt_freq(nh_part *p, lmr38020_state *c) {
    double v = nh_volts(p, PIN_RT_SYNC);
    if (v <= 0.001 || v >= 0.999)
        return;
    double rt_kohm = (RT_SENSE_OHMS * v / (1.0 - v)) * 1e-3;
    if (rt_kohm <= 0.1)
        return;
    double f_hz = pow(30970.0 / rt_kohm, 1.0 / 1.027) * 1e3;
    if (f_hz < FSW_MIN)
        f_hz = FSW_MIN;
    if (f_hz > FSW_MAX)
        f_hz = FSW_MAX;
    double ratio = f_hz / c->hertz;
    if (!c->control.first && (ratio < 0.9 || ratio > 1.1)) {
        c->hertz = f_hz;
        c->control.share = -1;
        nh_tune(p, ELEM_STAGE_HERTZ, f_hz);
    }
}

static void power(nh_part *p, void *state, bool on) {
    lmr38020_state *c = state;
    if (on)
        c->hertz = NUMBERS.hertz;
    converter_numbers k = make_numbers(c);
    converter_power(p, &k, &c->control, on);
}

static void wake(nh_part *p, void *state) {
    lmr38020_state *c = state;
    if (c->control.phase == CONVERTER_RUNS)
        update_rt_freq(p, c);
    converter_numbers k = make_numbers(c);
    converter_wake(p, &k, &c->control);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    lmr38020_state *c = state;
    converter_numbers k = make_numbers(c);
    converter_edge(p, &k, &c->control, pin, high);
}

const nh_model lmr38020_model = {
    .name = "lmr38020",
    .state_size = sizeof(lmr38020_state),
    .power = power,
    .wake = wake,
    .edge = edge,
};
