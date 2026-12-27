/* A linear charger for lithium cells, of which every number is a parameter: what the maker's table says and, where it
 * says nothing, the estimates that the package names. How it decides stands in model/charger. */
#include "nh_model.h"

/* The names that makers give to these pins. */
#if defined PIN_VCC
#define CHARGER_IN PIN_VCC
#elif defined PIN_VIN
#define CHARGER_IN PIN_VIN
#elif defined PIN_VDD
#define CHARGER_IN PIN_VDD
#elif defined PIN_IN
#define CHARGER_IN PIN_IN
#endif
#if defined PIN_BAT
#define CHARGER_OUT PIN_BAT
#elif defined PIN_VBAT
#define CHARGER_OUT PIN_VBAT
#elif defined PIN_OUT
#define CHARGER_OUT PIN_OUT
#endif
#if !defined PIN_PROG
#if defined PIN_ISET
#define PIN_PROG PIN_ISET
#elif defined PIN_IREF
#define PIN_PROG PIN_IREF
#endif
#endif
#if defined PIN_CHRG
#define CHARGES PIN_CHRG
#elif defined PIN_CHG
#define CHARGES PIN_CHG
#elif defined PIN_STAT
#define CHARGES PIN_STAT
#elif defined PIN_STAT1
#define CHARGES PIN_STAT1
#endif
#if defined PIN_STDBY
#define FULL PIN_STDBY
#elif defined PIN_DONE
#define FULL PIN_DONE
#elif defined PIN_STAT2
#define FULL PIN_STAT2
#endif
#if defined PIN_CE
#define ENABLE PIN_CE
#elif defined PIN_EN
#define ENABLE PIN_EN
#endif
#if defined PIN_TS
#define THERMISTOR PIN_TS
#elif defined PIN_TEMP
#define THERMISTOR PIN_TEMP
#elif defined PIN_NTC
#define THERMISTOR PIN_NTC
#endif

#include "model/charger/charger.h"

typedef struct cell_charger {
    charger_kind kind;
    charger control;
} cell_charger;

static bool allowed(nh_part *p) {
    bool on = true;
#ifdef ENABLE
    on = nh_level(p, ENABLE) == (nh_param(p, PARAM_ON_LEVEL) > 0);
#endif
#ifdef PARAM_COLD
    double at = nh_volts(p, THERMISTOR) / (nh_param(p, PARAM_SHARES) > 0 ? nh_volts(p, CHARGER_IN) : 1);
    on = on && at < nh_param(p, PARAM_COLD) && at > nh_param(p, PARAM_HOT);
#endif
    return on;
}

static void power(nh_part *p, void *state, bool on) {
    cell_charger *s = state;
    if (!on)
        return;
    double volts = nh_param(p, PARAM_FULL), less = nh_param(p, PARAM_LESS_FROM);
    s->kind = (charger_kind){
        .volts = volts,
        .again = nh_param(p, PARAM_AGAIN),
        .trickle = nh_param(p, PARAM_SLOW),
        .hysteresis = 0.02 * volts,
        .trickle_share = nh_param(p, PARAM_SLOW_SHARE),
        .end_share = nh_param(p, PARAM_END_SHARE),
        .above = 0.1,
        .above_off = 0.03,
        .amp_ohms = nh_param(p, PARAM_AMP_OHMS),
        .prog_volts = nh_param(p, PARAM_PROG_VOLTS),
        .most_ohms = nh_param(p, PARAM_MOST_OHMS),
        .least_ohms = nh_param(p, PARAM_LEAST_OHMS),
        .out_ohms = nh_param(p, PARAM_OUT_OHMS),
        .theta = nh_param(p, PARAM_THETA),
        .hot = {{less, 1}, {less + 10, 0}},
    };
    charger_power(p, &s->control);
    nh_wake_at(p, nh_now(p) + CHARGER_POLL);
}

static void wake(nh_part *p, void *state) {
    cell_charger *s = state;
    charger_step(p, &s->control, &s->kind, allowed(p));
#ifdef CHARGES
    nh_drive(p, CHARGES, s->control.mode == CHARGER_ON ? NH_LOW : NH_Z);
#endif
#ifdef FULL
    nh_drive(p, FULL, s->control.mode == CHARGER_DONE ? NH_LOW : NH_Z);
#endif
#ifdef PIN_PG
    nh_drive(p, PIN_PG, s->control.above ? NH_LOW : NH_Z);
#endif
    double busy = nh_param(p, PARAM_BUSY) - nh_param(p, PARAM_IDLE);
    nh_load(p, CHARGER_IN, s->control.mode == CHARGER_ON && busy > 0 ? busy : 0);
    nh_wake_at(p, nh_now(p) + CHARGER_POLL);
}

const nh_model cell_charger_model = {
    .name = "cell-charger",
    .state_size = sizeof(cell_charger),
    .power = power,
    .wake = wake,
};
