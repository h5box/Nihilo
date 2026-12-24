/* Top Power TP4054. */
#include "nh_model.h"

#define CHARGER_IN PIN_VCC
#define CHARGER_OUT PIN_BAT
#include "model/charger/charger.h"

static const charger_kind KIND = {
    .volts = 4.2,
    .again = 4.05,
    .trickle = 2.9,
    .hysteresis = 0.08,
    .end_share = 0.1,
    .above = 0.1,
    .above_off = 0.03,
    .prog_volts = 1,
    .most_ohms = 100e3, /* an estimate: the largest resistor of the maker is 11 kohm */
    .least_ohms = 990,  /* the least of the maker is 1 kohm */
    .out_ohms = 0.024,
    .theta = 125,
    .hot = {{115, 1}, {125, 0}},
};
#define CHARGING_AMPS 150e-6
#define REST_AMPS 45e-6 /* as the element `rest` has it */
#define WEAK_AMPS 20e-6

/* Two formulas, which meet at 0.15 A. */
static double amps_for(double ohms) {
    double amps = 1000 / ohms;
    return amps > 0.15 ? 1200 / (ohms + 4000.0 / 3) : amps;
}

static void power(nh_part *p, void *state, bool on) {
    nh_tune(p, ELEM_WEAK_AMPS, 0);
    if (!on)
        return;
    charger_power(p, state);
    nh_wake_at(p, nh_now(p) + CHARGER_POLL);
}

static void wake(nh_part *p, void *state) {
    charger *c = state;
    charger_kind k = KIND;
    double set = amps_for(c->ohms);
    k.amp_ohms = set * c->ohms;
    /* 25 mA with 10 kohm, 58 mA with 2 kohm, and a straight line over the conductance. */
    double trickle = 16.75e-3 + 82.5 / c->ohms;
    k.trickle_share = trickle < set ? trickle / set : 1;
    charger_step(p, c, &k, true);
    nh_drive(p, PIN_CHRG, c->mode == CHARGER_ON ? NH_LOW : NH_Z);
    nh_tune(p, ELEM_WEAK_AMPS, c->mode != CHARGER_ON && c->above ? WEAK_AMPS : 0);
    nh_load(p, PIN_VCC, c->mode == CHARGER_ON ? CHARGING_AMPS - REST_AMPS : 0);
    nh_wake_at(p, nh_now(p) + CHARGER_POLL);
}

const nh_model tp4054 = {
    .name = "tp4054",
    .state_size = sizeof(charger),
    .power = power,
    .wake = wake,
};
