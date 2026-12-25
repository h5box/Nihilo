/* TI LM5018MRX/NOPB 7.5..100 V, 300 mA COT forced-CCM synchronous buck converter (SNVS787I). */
#define CONVERTER_EN PIN_UVLO
#include "model/converter/converter.h"

#define RON_SENSE_OHMS 10e3 /* internal sense resistor from RON to RTN */
#define HERTZ_OHMS 1e10     /* Eq. 3 p. 10: tON = 1e-10 * RON / VIN -> fSW = 1e10 * VOUT / RON */
#define SLOWEST 100e3
#define FASTEST 1e6

static const converter_numbers BASE = {
    .hertz = 300e3,
    .every = 1,
    .volts = 1.225, /* Sec. 6.5 p. 5: VFB typ 1.225 V */
    .gain = 6.0,    /* estimate tuned for 100 uH / 22 uF 12 V COT loop */
    .lag = 80e-6,
    .henries = 100e-6,
    .most = 0.575, /* Sec. 6.5 p. 5: peak current limit 575 mA typ */
    .least = -1.0, /* Sec. 7.3.8 p. 10: forced CCM, no diode emulation */
    .pulses = 1,
    .rise = 1.5e-3,
    .too_much = 1.32, /* Sec. 6.5 p. 5: FB OVP 1.62 V / 1.225 V = 1.322 */
    .enough = 1.0,
    .shortest = 100e-9, /* Sec. 7.3.5 p. 10: min on-time 100 ns */
    .widest = 0.94,     /* Sec. 7.3.7 p. 10: min off-time 144 ns */
    .quiet = 1.75e-3,   /* Sec. 6.5 p. 5: IIN nonswitching 1.75 mA typ */
    .off = 50e-6,       /* Sec. 6.5 p. 5: shutdown current 50 uA typ */
    .transition = 20e-9,
    .charge = 6e-9,
    .high = 0.80, /* Sec. 6.5 p. 5: buck switch 0.8 ohm typ */
    .low = 0.45,  /* Sec. 6.5 p. 5: sync rectifier 0.45 ohm typ */
};

typedef struct chip {
    converter_state control;
    double hertz;
    double ron_ohms;
} chip;

static converter_numbers numbers(const chip *c) {
    converter_numbers k = BASE;
    k.hertz = c->hertz;
    return k;
}

static void update_vcc(nh_part *p, bool on) {
    nh_tune(p, ELEM_VCC_CTRL_VOLTS, on ? 3.3 : 0.0);
}

static void measure_ron(nh_part *p, chip *c) {
    double vin = nh_volts(p, PIN_VIN);
    double vron = nh_volts(p, PIN_RON);
    if (vin > 1.0 && vron > 0.01 && vron < vin - 0.01)
        c->ron_ohms = RON_SENSE_OHMS * (vin - vron) / vron;
    else
        c->ron_ohms = 200e3;
}

static void update_freq(nh_part *p, chip *c) {
    double wanted = c->ron_ohms > 1e3 ? c->control.against * HERTZ_OHMS / c->ron_ohms : FASTEST;
    if (wanted < SLOWEST)
        wanted = SLOWEST;
    if (wanted > FASTEST)
        wanted = FASTEST;
    double ratio = wanted / c->hertz;
    if (c->control.first || (ratio > 0.9 && ratio < 1.1))
        return;
    c->hertz = wanted;
    c->control.share = -1;
    nh_tune(p, ELEM_STAGE_HERTZ, wanted);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (on) {
        c->hertz = BASE.hertz;
        c->ron_ohms = 200e3;
    }
    update_vcc(p, on && nh_level(p, PIN_UVLO));
    converter_numbers k = numbers(c);
    converter_power(p, &k, &c->control, on);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    measure_ron(p, c);
    if (c->control.phase == CONVERTER_RUNS)
        update_freq(p, c);
    update_vcc(p, nh_level(p, PIN_UVLO));
    converter_numbers k = numbers(c);
    converter_wake(p, &k, &c->control);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_UVLO)
        update_vcc(p, high);
    converter_numbers k = numbers(c);
    converter_edge(p, &k, &c->control, pin, high);
}

const nh_model lm5018_model = {
    .name = "lm5018",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
