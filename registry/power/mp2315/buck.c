/* MPS MP2315 synchronous step-down converter (Rev. 1.01, 1/8/2014).
 * Wraps model/converter/converter.h with VCC bias regulator control, foldback frequency below VFB = 200 mV,
 * and checks that VCC is not shorted to ground when enabled. */
#define CONVERTER_EN PIN_EN_SYNC
#define PIN_VIN PIN_IN
#include "model/converter/converter.h"

#include <math.h>

static const converter_numbers NUMBERS = {
    .hertz = 500e3,
    .every = 1,
    .volts = 0.791, /* p. 3: VFB = 791 mV typ */
    .gain = 70,
    .lag = 80e-6,
    .henries = 5.5e-6, /* Fig. 9 (p. 16): 5.5 uH for 5 V / 3 A */
    .most = 5.5,       /* p. 3: ILIMIT = 5.5 A typ */
    .pulses = 2,
    .rise = 1.5e-3, /* p. 3: TSS = 1.5 ms typ */
    .patience = 24e-6,
    .lost = 0.5,
    .grace = 2e-3,
    .rest = 15e-3,
    .shortest = 60e-9, /* p. 3: TON_MIN = 60 ns typ */
    .widest = 0.95,    /* p. 3: DMAX = 95% typ */
    .quiet = 180e-6,   /* p. 3: Iq = 180 uA typ */
    .off = 1e-6,       /* p. 3: IIN shutdown <= 1 uA */
    .transition = 12e-9,
    .charge = 5e-9,
};

typedef struct chip {
    converter_state control;
    bool vcc_checked;
    bool vcc_fault;
    nh_time en_at;
    double hertz;
} chip;

static void update_vcc(nh_part *p, bool on) {
    if (!on) {
        nh_tune(p, ELEM_VCC_REG_VOLTS, 0.0);
        nh_tune(p, ELEM_AAM_SRC_VOLTS, 0.0);
        return;
    }
    double v = fmin(4.9, fmax(nh_volts(p, PIN_IN) - 0.3, 0.0));
    nh_tune(p, ELEM_VCC_REG_VOLTS, v);
    nh_tune(p, ELEM_AAM_SRC_VOLTS, v);
}

static converter_numbers numbers(const chip *c) {
    converter_numbers k = NUMBERS;
    k.hertz = c->hertz;
    return k;
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (on) {
        c->hertz = NUMBERS.hertz;
        c->vcc_checked = false;
        c->vcc_fault = false;
        c->en_at = nh_level(p, PIN_EN_SYNC) ? nh_now(p) : NH_NEVER;
    }
    update_vcc(p, on && nh_level(p, PIN_EN_SYNC));
    converter_numbers k = numbers(c);
    converter_power(p, &k, &c->control, on);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->vcc_fault)
        return;
    bool en = nh_level(p, PIN_EN_SYNC);
    update_vcc(p, en);
    if (en && !c->vcc_checked && c->en_at != NH_NEVER && nh_now(p) >= c->en_at + 200 * NH_US) {
        c->vcc_checked = true;
        if (nh_volts(p, PIN_VCC) < 3.0) {
            c->vcc_fault = true;
            nh_fault(p, "MP2315 VCC is %.2f V (expected 4.9 V): do not load or short VCC", nh_volts(p, PIN_VCC));
            update_vcc(p, false);
            converter_numbers k = numbers(c);
            converter_stop(p, &k, &c->control);
            return;
        }
    }
    /* Page 3: foldback frequency drops to 0.5 * fSW when VFB < 200 mV. */
    double wanted = nh_volts(p, PIN_FB) < 0.2 ? 0.5 * NUMBERS.hertz : NUMBERS.hertz;
    if (wanted != c->hertz && !c->control.first) {
        c->hertz = wanted;
        nh_tune(p, ELEM_STAGE_HERTZ, wanted);
    }
    converter_numbers k = numbers(c);
    converter_wake(p, &k, &c->control);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (c->vcc_fault)
        return;
    if (pin == PIN_EN_SYNC) {
        c->en_at = high ? nh_now(p) : NH_NEVER;
        c->vcc_checked = false;
        update_vcc(p, high);
    }
    converter_numbers k = numbers(c);
    converter_edge(p, &k, &c->control, pin, high);
}

const nh_model buck = {
    .name = "buck",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
