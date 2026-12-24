/* Top Power TP4056. */
#include "nh_model.h"

#define CHARGER_IN PIN_VCC
#define CHARGER_OUT PIN_BAT
#include "model/charger/charger.h"

static const charger_kind KIND = {
    .volts = 4.2,
    .again = 4.05,
    .trickle = 2.9,
    .hysteresis = 0.08,
    .trickle_share = 0.13,
    .end_share = 0.13,
    .above = 0.1,
    .above_off = 0.03,
    .amp_ohms = 1100,
    .prog_volts = 1,
    .most_ohms = 100e3, /* an estimate: the table of resistors ends at 30 kohm */
    .least_ohms = 1000, /* the least of the maker is 1.1 kohm */
    .out_ohms = 0.024,
    .theta = 85,
    .hot = {{140, 1}, {150, 0}},
};
#define CHARGING_AMPS 150e-6
#define REST_AMPS 55e-6 /* as the element `rest` has it */
#define COLD 0.8
#define HOT 0.45
#define UNUSED 0.05 /* of VCC: TEMP is grounded; an estimate */

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    charger_power(p, state);
    nh_wake_at(p, nh_now(p) + CHARGER_POLL);
}

static void wake(nh_part *p, void *state) {
    charger *c = state;
    double share = nh_volts(p, PIN_TEMP) / nh_volts(p, PIN_VCC);
    bool fit = share < UNUSED || (share > HOT && share < COLD);
    charger_step(p, c, &KIND, fit && nh_level(p, PIN_CE));
    nh_drive(p, PIN_CHRG, c->mode == CHARGER_ON ? NH_LOW : NH_Z);
    nh_drive(p, PIN_STDBY, c->mode == CHARGER_DONE ? NH_LOW : NH_Z);
    nh_load(p, PIN_VCC, c->mode == CHARGER_ON ? CHARGING_AMPS - REST_AMPS : 0);
    nh_wake_at(p, nh_now(p) + CHARGER_POLL);
}

const nh_model tp4056 = {
    .name = "tp4056",
    .state_size = sizeof(charger),
    .power = power,
    .wake = wake,
};
