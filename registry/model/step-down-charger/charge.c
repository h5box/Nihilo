/* A charger that steps down with one switch and a diode: trickle, constant current, constant voltage, end, and again.
 * Every number is a parameter: what the maker's table says and, where it says nothing, the estimates that the package
 * names. The switch is a P-channel transistor on the board between DRV and VG, or the element `high` of the part.
 *
 * Two halves: once in a period it decides how long the switch stays closed, and every TICK it looks at everything else.
 * Currents are volts over the shunt here, as they are for the chip, and a voltage is what the pin that it watches has.
 */
#include "nh_model.h"

/* The names that makers give to these pins. */
#if defined PIN_VCC
#define IN PIN_VCC
#elif defined PIN_VIN
#define IN PIN_VIN
#endif
#if defined PIN_CSP
#define SHUNT PIN_CSP
#elif defined PIN_VS
#define SHUNT PIN_VS
#endif
#if defined PIN_FB
#define WATCHED PIN_FB
#else
#define WATCHED PIN_BAT
#endif
#if defined PIN_DONE
#define FULL PIN_DONE
#elif defined PIN_STDBY
#define FULL PIN_STDBY
#endif

#define TICK (100 * NH_US)
#define REST_BEFORE_NEXT (100 * NH_NS)
#define FIRST (200 * NH_NS)

/* The loops, all estimates: shares of the full current for each share of the voltage that is wrong, and volts at the
 * switch for an error as large as the full current; each once in a period. */
#define VOLTS_GAIN 3.0
#define VOLTS_SUM 0.1
#define AMPS_GAIN 1.5
#define AMPS_SUM 0.05
#define DROP 0.4 /* V of the diode, until the loop knows better */

typedef enum { OFF, CHARGES, AFTER } stage;

typedef struct charger {
    uint8_t stage;
    bool alive, asleep, fast, blocked, pulses, closed, steady;
    nh_time began, pulse, looked, end_since, again_since; /* the last two 0: not */
    nh_time on;
    double target, most; /* V at the pin that it watches, and over the shunt */
    double set, sum;     /* what the current shall be, and the integral of its loop, V at the switch */
    double back_was, input_was;
    double gate;                       /* V of VG below the input */
    double back_peak;                  /* of the watched voltage when the switch opened */
    double valley, peak, mean, smooth; /* of the current; the last over some tens of periods */
    double rise, head; /* by how much it rises in 1 s for each V over the coil, and those volts at the last pulse */
} charger;

static double between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

/* Whether something has been so for as long as it takes. */
static bool lasts(nh_part *p, nh_time *since, bool is) {
    if (!is)
        *since = 0;
    else if (!*since)
        *since = nh_now(p);
    return is && (double)(nh_now(p) - *since) >= 1e12 * nh_param(p, PARAM_FILTER);
}

static nh_time period(nh_part *p) {
    return (nh_time)(1e12 / nh_param(p, PARAM_HERTZ));
}

static double sense(nh_part *p) {
    return nh_volts(p, SHUNT) - nh_volts(p, PIN_BAT);
}

static void high_side(nh_part *p, charger *c, bool on) {
    if (on == c->closed)
        return;
    c->closed = on;
#ifdef PIN_DRV
    /* Never both at once. */
    nh_tune(p, on ? ELEM_D_UP_CLOSED : ELEM_D_DOWN_CLOSED, 0);
    nh_tune(p, on ? ELEM_D_DOWN_CLOSED : ELEM_D_UP_CLOSED, 1);
#else
    nh_tune(p, ELEM_HIGH_CLOSED, on);
#endif
}

#if defined PIN_MPPT || defined PARAM_FLOOR
/* How much more the input has than it may sink to, as a share of that. */
static double spare(nh_part *p) {
#ifdef PIN_MPPT
    return nh_volts(p, PIN_MPPT) / nh_param(p, PARAM_TRACK) - 1;
#else
    return nh_volts(p, IN) / nh_param(p, PARAM_FLOOR) - 1;
#endif
}
#endif

/* VG follows the input down to ground and not below it. */
static void gate_supply(nh_part *p, charger *c) {
#ifdef PIN_DRV
    double volts = between(nh_volts(p, IN), 0, nh_param(p, PARAM_GATE_VOLTS));
    if (volts < c->gate || volts > c->gate + 0.05) {
        c->gate = volts;
        nh_tune(p, ELEM_GATE_VOLTS, volts);
    }
#else
    (void)p, (void)c;
#endif
}

static void stops(nh_part *p, charger *c) {
    high_side(p, c, false);
    c->pulses = false;
}

static void starts(nh_part *p, charger *c) {
    if (c->pulses)
        return;
    c->pulses = true;
    c->set = 0;
    c->sum = nh_volts(p, PIN_BAT);
    c->back_was = nh_volts(p, WATCHED);
#if defined PIN_MPPT || defined PARAM_FLOOR
    c->input_was = spare(p);
#endif
    c->valley = c->peak = c->mean = c->smooth = c->rise = 0;
}

static void enter(nh_part *p, charger *c, stage to) {
    c->stage = to;
    c->end_since = c->again_since = 0;
    c->target = nh_param(p, PARAM_FULL);
    if (to == CHARGES)
        c->fast = nh_volts(p, WATCHED) > nh_param(p, PARAM_SLOW) * c->target;
    if (to == AFTER)
        c->target *= nh_param(p, PARAM_AFTER);
    if (to == OFF || c->target <= 0)
        stops(p, c);
    else
        starts(p, c);
    nh_drive(p, PIN_CHRG, to == CHARGES ? NH_LOW : NH_Z);
    nh_drive(p, FULL, to == AFTER ? NH_LOW : NH_Z);
    nh_tune(p, ELEM_SELF_AMPS, nh_param(p, to == CHARGES ? PARAM_BUSY : PARAM_IDLE));
}

/* Of the voltage at the full cell: one pin chooses between two kinds of cells. */
static double whole(nh_part *p) {
#ifdef PIN_CS
    double at = nh_volts(p, PIN_CS) / between(nh_volts(p, PIN_VREG), 1, 100);
    return at > 0.75 ? 1 : at > 0.25 ? nh_param(p, PARAM_OTHER) : 0;
#else
    (void)p;
    return 1;
#endif
}

static bool allowed(nh_part *p, charger *c) {
    double over = nh_volts(p, IN) - nh_volts(p, PIN_BAT);
    c->asleep = over < nh_param(p, c->asleep ? PARAM_AWAKE : PARAM_ASLEEP);
    bool on = !c->asleep;
#ifdef PIN_CS
    on = on && whole(p) > 0;
#endif
#ifdef PIN_TS
    double at = nh_volts(p, PIN_TS) / nh_volts(p, nh_param(p, PARAM_TS_OF_INPUT) > 0 ? IN : PIN_VREG);
    /* On ground nobody asks for the temperature: which voltage counts as ground is an estimate. */
    on = on && (at < 0.05 || (at > nh_param(p, PARAM_HOT) && at < nh_param(p, PARAM_COLD)));
#endif
    return on;
}

static void looks(nh_part *p, charger *c) {
    c->looked = nh_now(p);
    gate_supply(p, c);
    if (!allowed(p, c)) {
        if (c->stage != OFF)
            enter(p, c, OFF);
        return;
    }
    if (c->stage == OFF)
        enter(p, c, CHARGES);
    double full = nh_param(p, PARAM_FULL) * whole(p), back = nh_volts(p, WATCHED);
    c->target = c->stage == AFTER ? full * nh_param(p, PARAM_AFTER) : full;
    double slow = nh_param(p, PARAM_SLOW) * full, share = nh_param(p, PARAM_SLOW_SHARE);
#ifdef PIN_RTRICK
    share += (1 - share) * nh_volts(p, PIN_RTRICK);
#endif
    c->fast = back > (c->fast ? slow - nh_param(p, PARAM_SLOW_BACK) * full : slow);
    c->most = nh_param(p, PARAM_SENSE) * (c->fast ? 1 : share);
    /* The current is small enough for the end only where the voltage is why. */
    bool near = back > 0.995 * full;
    if (c->stage == CHARGES &&
        lasts(p, &c->end_since, c->fast && near && c->smooth < nh_param(p, PARAM_END_SHARE) * nh_param(p, PARAM_SENSE)))
        enter(p, c, AFTER);
    else if (c->stage == AFTER) {
        bool again = back < nh_param(p, PARAM_AGAIN) * full;
        if (nh_param(p, PARAM_AGAIN_SHARE) > 0)
            again = c->smooth > nh_param(p, PARAM_AGAIN_SHARE) * nh_param(p, PARAM_SENSE);
        if (lasts(p, &c->again_since, again))
            enter(p, c, CHARGES);
    }
}

/* The mean of the period that ended. When the coil ran empty in it, part of it was without a current. */
static void measures(charger *c, double now, double battery, double length) {
    double flows = length;
    if (now < 0.05 * c->peak && c->head > 0)
        flows = between((double)c->on * (1 + c->head / (battery + DROP)), 0, length);
    c->mean = c->on ? (now + c->peak) / 2 * flows / length : now;
    c->smooth += (c->mean - c->smooth) / 32;
    c->valley = now;
}

static void waits(nh_part *p, charger *c, nh_time length) {
    nh_wake_at(p, c->began + length);
}

static void pulse(nh_part *p, charger *c) {
    nh_time whole_period = period(p);
    double length = (double)whole_period, in = nh_volts(p, IN), battery = nh_volts(p, PIN_BAT),
           back = nh_volts(p, WATCHED);
    /* The current is lowest here and highest where the switch opens: between them lies the mean. */
    if (c->on && !c->steady)
        back = (back + c->back_peak) / 2;
    double full = nh_param(p, PARAM_SENSE);
    c->began = nh_now(p);
    gate_supply(p, c);
    measures(c, sense(p), battery, length);

    double by = VOLTS_SUM * (1 - back / c->target) - VOLTS_GAIN * (back - c->back_was) / c->target;
#if defined PIN_MPPT || defined PARAM_FLOOR
    double input = spare(p), by_input = VOLTS_SUM * input + VOLTS_GAIN * (input - c->input_was);
    by = by < by_input ? by : by_input;
    c->input_was = input;
#endif
    c->set = between(c->set + full * by, 0, c->most);
    c->back_was = back;

    double wrong = (c->set - c->mean) / full;
    c->sum = between(c->sum + AMPS_SUM * wrong, 0, in);
    double on = length * (c->sum + AMPS_GAIN * wrong + DROP) / ((in > 1 ? in : 1) + DROP);
    c->head = in - battery;
    /* No peak beyond twice the full current. */
    double room =
        c->rise > 0 ? (2 * full - c->valley) / (c->rise * (c->head > 0.1 ? c->head : 0.1)) * 1e12 : (double)FIRST;
    on = on < room ? on : room;

    c->blocked = back > c->target * nh_param(p, c->blocked ? PARAM_TOO_MUCH_OFF : PARAM_TOO_MUCH);
    double widest = nh_param(p, PARAM_WIDEST);
    c->steady = false;
    if (c->blocked || c->set <= 0 || on < 1e12 * nh_param(p, PARAM_SHORTEST)) {
        high_side(p, c, false);
        c->on = 0;
        c->peak = c->valley;
    } else if (widest >= 1 && on > length - (double)REST_BEFORE_NEXT) {
        /* It does not open at all. */
        high_side(p, c, true);
        c->on = whole_period;
        c->steady = true;
        c->peak = c->valley;
    } else {
        on = on < widest * length ? on : widest * length;
        c->on = (nh_time)on;
        c->pulse = c->began;
        high_side(p, c, true);
        nh_wake_at(p, c->pulse + c->on);
        return;
    }
    waits(p, c, whole_period);
}

static void power(nh_part *p, void *state, bool on) {
    charger *c = state;
    c->alive = on;
    c->closed = true;
    high_side(p, c, false);
#ifdef PIN_DRV
    c->gate = 0;
    nh_tune(p, ELEM_GATE_VOLTS, 0);
#endif
    if (!on)
        return;
    c->asleep = true;
    enter(p, c, OFF);
    nh_wake_at(p, nh_now(p) + TICK);
}

static void wake(nh_part *p, void *state) {
    charger *c = state;
    if (!c->alive)
        return;
    if (c->pulses && c->closed && !c->steady) {
        c->peak = sense(p);
        c->back_peak = nh_volts(p, WATCHED);
        if (c->head > 0.1 && c->peak > c->valley)
            c->rise = (c->peak - c->valley) / (c->head * (double)(nh_now(p) - c->pulse) / 1e12);
        high_side(p, c, false);
        waits(p, c, period(p));
        return;
    }
    if (!c->pulses || nh_now(p) - c->looked >= TICK)
        looks(p, c);
    if (c->pulses)
        pulse(p, c);
    else
        nh_wake_at(p, nh_now(p) + TICK);
}

const nh_model step_down_charger_model = {
    .name = "step-down-charger",
    .state_size = sizeof(charger),
    .power = power,
    .wake = wake,
};
