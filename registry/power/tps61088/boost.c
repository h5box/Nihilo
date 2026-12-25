/* TI TPS61088 / TPS61088-Q1 synchronous boost converter after SLVSE52A (Rev. A, Nov 2018).
 * Wraps model/boost/boost.h, measures external RFREQ (FSW to SW) and RILIM (ILIM to AGND) programming
 * resistors, updates VCC from max(VIN, VOUT) up to 5.8 V, and faults when RFREQ or RILIM is missing. */
#include "model/boost/boost.h"

#include <math.h>

static const boost_numbers BASE = {
    .hertz = 600e3,
    .volts = 1.204, /* Section 7.5 (p. 6): VREF typ 1.204 V in PWM */
    .rest = 1.212,  /* Section 7.5 (p. 6): PFM reference 1.212 V */
    .pulses = 4,
    .through = 0.97,
    .again = 0.95,
    .too_much = 13.2, /* Section 7.5 (p. 7): VOVP typ 13.2 V, 0.25 V hysteresis */
    .enough = 12.95,
    .gain = 80,
    .lag = 60e-6,
    .henries = 1.2e-6,
    .most = 11.4, /* Section 7.5 (p. 6): typ 11.4 A at RILIM = 49.9 k, PFM */
    .shortest = 90e-9,
    .least_off = 90e-9,
    .charge_low = 1.0,
    .charge_from = 1.0,
    .charge_more = 1.5,
    .weak = 2.0,
    .rise = 1.5e-3,
    .quiet_in = 1e-6,
    .quiet_out = 110e-6,
    .off = 1e-6,
    .transition = 12e-9, /* estimate fitted to Fig. 1/2 efficiency curves */
    .charge = 10e-9,     /* estimate for 18/19.5 mohm power FET gate charge */
};

typedef struct chip {
    boost_state control;
    double hertz;
    double ilim;
    bool checked;
} chip;

static void update_vcc(nh_part *p, bool on) {
    if (!on) {
        nh_tune(p, ELEM_VCC_REG_VOLTS, 0.0);
        return;
    }
    double rail = fmax(nh_volts(p, PIN_VIN), nh_volts(p, PIN_VOUT));
    nh_tune(p, ELEM_VCC_REG_VOLTS, fmin(5.8, fmax(rail - 0.15, 0.0)));
}

/* Measure RFREQ between FSW and SW, and RILIM between ILIM and AGND (Section 8.3.3-8.3.4, pp. 12-13). */
static void read_program_resistors(nh_part *p, chip *c) {
    c->checked = true;
    double i_ilim = fabs(nh_amps(p, ELEMENT_ILIM_REF));
    double r_ilim = i_ilim > 1e-9 ? (0.6 / i_ilim) - 100.0 : 1e9;
    if (r_ilim < 20e3 || r_ilim > 1e6) {
        nh_fault(p, "ILIM resistor is %.0f ohm (expected 45 k to 500 k to AGND per datasheet Section 8.3.4)", r_ilim);
    } else {
        /* Section 7.5 (p. 6): 49.9 k yields 11.4 A typ in PFM (MODE high/open) or 8.7 A in FPWM (MODE low). */
        double scale = nh_level(p, PIN_MODE) ? 569e3 : 434e3;
        c->ilim = boost_between(scale / r_ilim, 2.0, 13.0);
    }

    double i_fsw = fabs(nh_amps(p, ELEMENT_FSW_REF));
    double r_fsw = i_fsw > 1e-9 ? (0.5 / i_fsw) - 1000.0 : 1e9;
    if (r_fsw < 20e3 || r_fsw > 1.5e6) {
        nh_fault(p, "FSW resistor is %.0f ohm (expected 45 k to 900 k from FSW to SW per Section 8.3.3)", r_fsw);
    } else {
        /* Section 7.5 & Eq. 5 (pp. 6, 16): RFREQ=301 k -> 500 kHz, 255 k -> 600 kHz, 53.6 k -> 2 MHz. */
        double f = boost_between(1.5e11 / r_fsw, 200e3, 2.2e6);
        c->hertz = f;
        nh_tune(p, ELEM_STAGE_HERTZ, f);
    }
}

static boost_numbers numbers(const chip *c) {
    boost_numbers k = BASE;
    k.hertz = c->hertz;
    k.most = c->ilim;
    return k;
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (on) {
        c->hertz = BASE.hertz;
        c->ilim = BASE.most;
        c->checked = false;
    }
    update_vcc(p, on && nh_level(p, PIN_EN));
    boost_numbers k = numbers(c);
    boost_power(p, &k, &c->control, on);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (!c->checked && nh_level(p, PIN_EN))
        read_program_resistors(p, c);
    update_vcc(p, nh_level(p, PIN_EN));
    boost_numbers k = numbers(c);
    boost_wake(p, &k, &c->control);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin == PIN_EN) {
        update_vcc(p, high);
        if (high && !c->checked)
            read_program_resistors(p, c);
    }
    boost_numbers k = numbers(c);
    boost_edge(p, &k, &c->control, pin, high);
}

const nh_model boost = {
    .name = "boost",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
