/* TI BQ24650, after the datasheet SLUSA75. Two halves: once in 1.67 us it decides how long the high side stays closed,
 * and every 200 us it looks at everything else: the input, the battery, its warmth, and how far the charge is.
 *
 * Currents are volts between SRP and SRN here, as they are for the chip. */
#include "nh_model.h"

#define TICK (200 * NH_US)
#define PERIOD ((nh_time)(1e12 / 600e3))
#define DEAD (30 * NH_NS)
#define SHORTEST (50 * NH_NS)
#define REFRESH (80 * NH_NS)
#define FIRST (100 * NH_NS)
#define REST_BEFORE_NEXT (100 * NH_NS)

#define FULL 2.1
#define AGAIN 2.05
#define LOW_UP 1.55
#define LOW_DOWN 1.45
#define INPUT 1.2

#define FAST 40e-3
#define SLOW 4e-3
#define WAKE 1.25e-3
#define END 4e-3
#define SYNCHRONOUS 5e-3
#define MOST 80e-3
#define BODY 0.7 /* V that the low side drops while it is open */

/* The control loops, all estimates. The document says that a coil and a capacitor of 12 to 17 kHz suit them. Of the
 * current: about 10 kHz with the coils of table 1, and the integral from 2 kHz on. Of the two voltages: about 5 kHz
 * with the capacitors there, and the integral from 1 kHz on. */
#define AMPS_GAIN 30.0
#define AMPS_SUM 0.6 /* in every period */
#define VOLTS_GAIN 0.06
#define VOLTS_SUM 6e-4

typedef enum { OFF, WAITS, PROBES, WAKES, CHARGES, FULL_NOW, FAILED } stage;
typedef enum { NOT, PULSE, REFRESHED, OPENS, HIGH_ENDS, LOW_BEGINS, LOW_ENDS } step;

typedef struct chip {
    uint8_t stage, step;
    bool alive, low, asleep, enabled, over, hot, fast, full_said, too_much, steady;
    nh_time low_since, sleep_since, over_since, ts_since, fast_since, end_since, again_since, ok_since; /* 0: not */
    nh_time began, looked, stage_since, pre_since, ramp_since;
    nh_time on, pulse; /* how long the high side is closed, and since when */
    double set, sum;   /* what the current shall be, V, and the integral of its loop, V at PH */
    double volts_was, input_was;
    double valley, peak, mean, rise; /* of the current, and by how much it rises in 1 s for each V over the coil */
    double head;                     /* V over the coil at the last pulse */
} chip;

static double between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

/* Whether something has been so for as long as it takes. */
static bool lasts(nh_part *p, nh_time *since, bool is, nh_time need) {
    if (!is)
        *since = 0;
    else if (!*since)
        *since = nh_now(p);
    return is && nh_now(p) - *since >= need;
}

static void high_side(nh_part *p, bool on) {
    nh_tune(p, ELEM_H_DOWN_CLOSED, !on);
    nh_tune(p, ELEM_H_UP_CLOSED, on);
}
static void low_side(nh_part *p, bool on) {
    nh_tune(p, ELEM_L_DOWN_CLOSED, !on);
    nh_tune(p, ELEM_L_UP_CLOSED, on);
}

static double sense(nh_part *p) {
    return nh_volts(p, PIN_SRP) - nh_volts(p, PIN_SRN);
}

static void stops(nh_part *p, chip *c) {
    high_side(p, false);
    low_side(p, false);
    c->step = NOT;
}

static void starts(nh_part *p, chip *c) {
    if (c->step != NOT)
        return;
    c->step = PULSE;
    c->set = 0;
    c->sum = nh_volts(p, PIN_SRN) / 2;
    c->volts_was = nh_volts(p, PIN_VFB);
    c->input_was = nh_volts(p, PIN_MPPSET);
    c->valley = c->peak = c->mean = c->rise = 0;
    c->ramp_since = nh_now(p);
}

static void tells(nh_part *p, const chip *c) {
    bool charges = c->stage == CHARGES && !c->hot;
    nh_drive(p, PIN_STAT1, charges ? NH_LOW : NH_Z);
    nh_drive(p, PIN_STAT2, c->stage == FULL_NOW ? NH_LOW : NH_Z);
}

/* Figure 10: whether the battery is too warm or too cold. To begin, it has to be cooler than to go on. */
static bool beyond(nh_part *p, bool begins) {
    double share = nh_volts(p, PIN_TS) / between(nh_volts(p, PIN_VREF), 1, 4);
    return begins ? share > 0.731 || share < 0.475 : share > 0.735 || share < 0.45;
}

static void enter(nh_part *p, chip *c, stage to) {
    c->stage = to;
    c->stage_since = nh_now(p);
    c->end_since = c->again_since = c->fast_since = 0;
    stops(p, c);
    if (to == CHARGES) {
        c->fast = nh_volts(p, PIN_VFB) > LOW_UP;
        c->pre_since = nh_now(p);
        c->ts_since = 0;
        c->hot = beyond(p, true);
    }
    if ((to == CHARGES && !c->hot) || to == WAKES)
        starts(p, c);
    /* The 6 mA with which it looks for a battery, and the 2 mA of a fault. */
    nh_tune(p, ELEM_PROBE_AMPS, to == PROBES ? 6e-3 : to == FAILED ? 2e-3 : 0);
    tells(p, c);
}

/* Section 8.3.7: whether anything forbids to charge, the temperature aside. */
static bool allowed(nh_part *p, chip *c) {
    double in = nh_volts(p, PIN_VCC), battery = nh_volts(p, PIN_SRN), set = nh_volts(p, PIN_MPPSET);
    c->low = in < (c->low ? 4.35 : 4.1);
    c->enabled = set > (c->enabled ? 75e-3 : 175e-3);
    if (lasts(p, &c->sleep_since, c->asleep != (in - battery < (c->asleep ? 0.6 : 0.1)),
              (c->asleep ? 30 : 100) * NH_MS)) {
        c->asleep = !c->asleep;
        c->sleep_since = 0;
    }
    if (lasts(p, &c->over_since, c->over != (in > (c->over ? 31 : 32)), (c->over ? 20 : 1) * NH_MS)) {
        c->over = !c->over;
        c->over_since = 0;
    }
    bool awake = !c->asleep;
    nh_tune(p, ELEM_RUN_REF_VOLTS, awake ? 2 : 0);
    nh_tune(p, ELEM_RUN_DRIVE_VOLTS, awake && c->enabled ? 2 : 0);
    nh_tune(p, ELEM_SELF_AMPS, !awake ? 15e-6 : c->enabled ? 2e-3 : 0.7e-3);
    bool up = nh_volts(p, PIN_VREF) > 3 && nh_volts(p, PIN_REGN) > 4;
    return awake && c->enabled && !c->low && !c->over && up;
}

static bool too_warm_or_cold(nh_part *p, chip *c) {
    bool bad = beyond(p, c->hot);
    if (lasts(p, &c->ts_since, bad != c->hot, (c->hot ? 20 : 400) * NH_MS)) {
        c->hot = bad;
        c->ts_since = 0;
        return true;
    }
    return false;
}

static void charges(nh_part *p, chip *c, double back) {
    if (too_warm_or_cold(p, c)) {
        if (c->hot)
            stops(p, c);
        else
            starts(p, c);
        c->pre_since = nh_now(p);
        tells(p, c);
    }
    if (c->hot)
        return;
    if (lasts(p, &c->fast_since, c->fast ? back < LOW_DOWN : back > LOW_UP, 25 * NH_MS)) {
        c->fast = !c->fast;
        c->fast_since = 0;
        c->pre_since = c->ramp_since = nh_now(p);
    }
    if (!c->fast && nh_now(p) - c->pre_since > 1800 * NH_S) {
        nh_note(p, "30 minutes of precharge did not bring the battery up: a fault");
        enter(p, c, FAILED);
        return;
    }
    bool end = nh_level(p, PIN_TERM_EN) && back > AGAIN && c->mean < END;
    if (lasts(p, &c->end_since, end && nh_now(p) - c->ramp_since > 13 * NH_MS, 100 * NH_MS))
        enter(p, c, FULL_NOW);
}

static void looks(nh_part *p, chip *c) {
    double back = nh_volts(p, PIN_VFB);
    nh_time here = nh_now(p) - c->stage_since;
    c->looked = nh_now(p);
    if (!allowed(p, c)) {
        c->ok_since = 0;
        if (c->stage != OFF)
            enter(p, c, OFF);
        return;
    }
    switch ((stage)c->stage) {
    case OFF:
        if (lasts(p, &c->ok_since, true, 30 * NH_MS))
            enter(p, c, WAITS);
        return;
    case WAITS:
        if (here >= 1470 * NH_MS)
            enter(p, c, PROBES);
        return;
    case PROBES:
        if (back < LOW_UP)
            enter(p, c, WAKES);
        else if (here >= NH_S)
            enter(p, c, CHARGES);
        return;
    case WAKES:
        if (back > AGAIN)
            enter(p, c, PROBES);
        else if (here >= 500 * NH_MS)
            enter(p, c, CHARGES);
        return;
    case CHARGES:
        charges(p, c, back);
        return;
    case FULL_NOW:
        if (lasts(p, &c->again_since, back < AGAIN, 10 * NH_MS))
            enter(p, c, PROBES);
        return;
    case FAILED:
        if (back > AGAIN)
            enter(p, c, PROBES);
        return;
    }
}

/* What the current may be now: the full one climbs in eight steps. */
static double most(nh_part *p, const chip *c) {
    if (c->stage == WAKES)
        return WAKE;
    if (!c->fast)
        return SLOW;
    double steps = (double)((nh_now(p) - c->ramp_since) / (1600 * NH_US) + 1);
    return FAST * between(steps, 1, 8) / 8;
}

/* The mean of the period that ended. When the coil ran empty in it, most of it was without a current. */
static void measures(chip *c, double now, double battery) {
    double whole = (double)PERIOD, flows = whole;
    if (now < 0.5e-3 && c->head > 0)
        flows = between((double)c->on * (1 + c->head / (battery + BODY)), 0, whole);
    c->mean = c->on ? (now + c->peak) / 2 * flows / whole : now;
    c->valley = now;
}

static void ends_pulse(nh_part *p, chip *c) {
    c->step = PULSE;
    nh_wake_at(p, c->began + PERIOD);
}

static void opens(nh_part *p, chip *c) {
    c->pulse = nh_now(p);
    high_side(p, true);
    c->step = HIGH_ENDS;
    nh_wake_at(p, c->pulse + c->on);
}

/* Fixed frequency. `sum` and the error give the volts that PH shall have on average, and these a share of VCC. */
static void pulse(nh_part *p, chip *c) {
    double in = nh_volts(p, PIN_VCC), battery = nh_volts(p, PIN_SRN), back = nh_volts(p, PIN_VFB);
    double input = nh_volts(p, PIN_MPPSET);
    c->began = nh_now(p);
    measures(c, sense(p), battery);

    double by_volts = VOLTS_SUM * (FULL - back) - VOLTS_GAIN * (back - c->volts_was);
    double by_input = VOLTS_SUM * (input - INPUT) + VOLTS_GAIN * (input - c->input_was);
    c->set = between(c->set + (by_volts < by_input ? by_volts : by_input), 0, most(p, c));
    c->volts_was = back;
    c->input_was = input;

    bool much = back > FULL * (c->too_much ? 1.02 : 1.04);
    if (much != c->too_much) {
        c->too_much = much;
        nh_tune(p, ELEM_BLEED_AMPS, much ? 6e-3 : 0);
    }

    double wrong = c->set - c->mean, whole = (double)PERIOD;
    c->sum = between(c->sum + AMPS_SUM * wrong, 0, in);
    double on = whole * (c->sum + AMPS_GAIN * wrong) / (in > 1 ? in : 1);
    c->head = in - battery;
    double room = c->rise > 0 ? (MOST - c->valley) / (c->rise * (c->head > 0.1 ? c->head : 0.1)) * 1e12 : (double)FIRST;
    on = on < room ? on : room;

    bool stays = c->steady;
    c->steady = false;
    if (much || c->set <= 0 || on < (double)SHORTEST) {
        high_side(p, false);
        low_side(p, false);
        c->on = 0;
        c->peak = c->valley;
        ends_pulse(p, c);
        return;
    }
    if (nh_volts(p, PIN_BTST) - nh_volts(p, PIN_PH) < 4.2) {
        /* The capacitor of the high side is empty: the low side closes for a moment. */
        c->on = (nh_time)between(on, (double)SHORTEST, whole - (double)(REFRESH + 3 * DEAD + REST_BEFORE_NEXT));
        high_side(p, false);
        c->step = REFRESHED;
        nh_wake_at(p, nh_now(p) + DEAD);
        return;
    }
    if (on > whole - (double)REST_BEFORE_NEXT) {
        /* It does not open at all. */
        c->on = PERIOD;
        c->steady = true;
        if (!stays)
            high_side(p, true);
        c->peak = c->valley;
        ends_pulse(p, c);
        return;
    }
    c->on = (nh_time)on;
    opens(p, c);
}

/* The low side opens again where the current would fall below 5 mV. */
static void low_begins(nh_part *p, chip *c) {
    nh_time end = c->began + PERIOD - DEAD, now = nh_now(p);
    double battery = nh_volts(p, PIN_SRN), falls = c->rise * (battery > 0.1 ? battery : 0.1);
    double rest = falls > 0 ? (c->peak - SYNCHRONOUS) / falls * 1e12 : 0;
    if (c->mean < WAKE || battery < 2 || rest < (double)DEAD || end < now + DEAD) {
        ends_pulse(p, c);
        return;
    }
    low_side(p, true);
    c->step = LOW_ENDS;
    nh_wake_at(p, rest < (double)(end - now) ? now + (nh_time)rest : end);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    c->alive = on;
    if (!on)
        return;
    c->asleep = true;
    c->low = true;
    enter(p, c, OFF);
    nh_wake_at(p, nh_now(p) + TICK);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (!c->alive)
        return;
    switch ((step)c->step) {
    case NOT:
    case PULSE:
        if (c->step == NOT || nh_now(p) - c->looked >= TICK)
            looks(p, c);
        if (c->step == NOT)
            nh_wake_at(p, nh_now(p) + TICK);
        else
            pulse(p, c);
        return;
    case REFRESHED:
        low_side(p, true);
        c->step = OPENS;
        nh_wake_at(p, nh_now(p) + REFRESH);
        return;
    case OPENS:
        low_side(p, false);
        c->step = LOW_BEGINS;
        c->pulse = 0;
        nh_wake_at(p, nh_now(p) + DEAD);
        return;
    case HIGH_ENDS:
        c->peak = sense(p);
        if (c->head > 0.1 && c->peak > c->valley)
            c->rise = (c->peak - c->valley) / (c->head * (double)(nh_now(p) - c->pulse) / 1e12);
        high_side(p, false);
        c->step = LOW_BEGINS;
        nh_wake_at(p, nh_now(p) + DEAD);
        return;
    case LOW_BEGINS:
        if (!c->pulse) /* after the capacitor was filled */
            opens(p, c);
        else
            low_begins(p, c);
        return;
    case LOW_ENDS:
        low_side(p, false);
        ends_pulse(p, c);
        return;
    }
}

const nh_model bq24650 = {
    .name = "bq24650",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
};
