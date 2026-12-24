/* Microchip MCP73831-2ACI. */
#include "nh_model.h"

#define CHARGER_IN PIN_VDD
#define CHARGER_OUT PIN_VBAT
#include "model/charger/charger.h"

static const charger_kind KIND = {
    .volts = 4.2,
    .again = 0.965 * 4.2,
    .trickle = 0.665 * 4.2,
    .hysteresis = 0.11,
    .trickle_share = 0.1,
    .end_share = 0.075,
    .above = 0.15,
    .above_off = 0.05,
    .amp_ohms = 1000,
    .prog_volts = 1,
    .most_ohms = 100e3, /* the part leaves off between 70 and 200 kohm */
    .least_ohms = 1900, /* 2 kohm less its tolerance */
    .out_ohms = 0.052,
    .theta = 230,
    /* read from figure 4-2 */
    .hot = {{80, 1}, {85, 0.89}, {97, 0.6}, {103, 0.45}, {115, 0.15}, {125, 0.04}, {150, 0}},
};
#define NO_CELL (4.2 + 0.1)
#define CHARGING_AMPS 510e-6
#define DONE_AMPS 53e-6
#define OFF_AMPS 25e-6

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    charger_power(p, state);
    nh_wake_at(p, nh_now(p) + CHARGER_POLL);
}

static void wake(nh_part *p, void *state) {
    charger *c = state;
    /* The pin gives 6 uA: without a cell they lift it. */
    charger_step(p, c, &KIND, nh_volts(p, PIN_VBAT) < NO_CELL);
    nh_drive(p, PIN_STAT, c->mode == CHARGER_ON ? NH_LOW : c->mode == CHARGER_DONE ? NH_HIGH : NH_Z);
    nh_load(p, PIN_VDD,
            c->mode == CHARGER_ON      ? CHARGING_AMPS
            : c->mode == CHARGER_DONE  ? DONE_AMPS
            : c->ohms > KIND.most_ohms ? OFF_AMPS
                                       : DONE_AMPS);
    nh_wake_at(p, nh_now(p) + CHARGER_POLL);
}

const nh_model mcp73831 = {
    .name = "mcp73831",
    .state_size = sizeof(charger),
    .power = power,
    .wake = wake,
};
