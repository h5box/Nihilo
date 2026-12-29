/* IP2326: steps 5 V up into two or three lithium cells. Typical values of the sheet, V1.11. */
#include "nh_model.h"

#define PERIOD (2 * NH_US)
#define STEP 2e-6
#define HENRIES 2.2e-6
#define TICK NH_MS

#define CUT 1e9
#define CLOSED 45e-3
#define SWITCHES 60e-3

/* Volts of the battery, for each number of cells. */
static const double FULL[] = {8.4, 12.6}, AGAIN[] = {8, 12}, TRICKLES[] = {6, 9};
static const double QUIET[] = {20e-3, 30e-3}; /* A from VIN while it works */
#define FLAT 3.6
#define FLAT_AMPS 50e-3
#define TRICKLE_AMPS 100e-3
#define TOO_MUCH 1.06 /* of the full voltage, at VSYS */

/* What the resistors at the four pins choose: 1, 68, 120 kohm and none. */
static const double LESS[] = {0.3, 0.2, 0.1, 0}, WEAK[] = {4.25, 4.35, 4.45, 4.65};
static const double OVER[2][4] = {{1e3, 8, 8.4, 8.75}, {1e3, 10.3, 10.8, 11.25}};
static const double HOURS[] = {0, 4, 12, 24};
#define SET_OHMS 10e3 /* behind ISET */
#define SET_VOLTS 90e3
#define MOST_AMPS 1.65 /* with the tolerance of the largest current */

#define END_AMPS 0.2
#define END_TIME (30 * NH_S)
#define REST_TIME (10 * NH_MS) /* before the battery is measured */

#define COLD 1.32
#define WARM 0.56
#define HOT 0.43
#define THETA 60.0
#define TOO_HOT 135.0
#define COOL 110.0

#define BALANCE 4.1

/* Amperes in the coil for each second and each ampere or volt that is missing. */
#define AMPS_GAIN 15e3
#define VOLTS_GAIN 60e3
#define COIL_MOST 5.0
/* Once the current has stayed the same for so many periods, by A in each, it looks once in a TICK, or when one of the
 * voltages between which the coil lies has moved, V: 4 mV are some 30 mA there. */
#define CALM_PERIODS 16
#define CALM_AMPS 0.2e-3
#define CALM_COIL 2e-3
#define MOVES 4e-3
#define GIVES 0.02       /* A */
#define TRANSITION 19e-9 /* s: with VSYS and the current of the coil this is lost in every period */

typedef enum mode { WAITS, CHARGES, RESTS, FILLED } mode;

typedef struct chip {
    uint8_t mode;
    bool three, on, linear, trickles, flat, too_hot, over, high_too_much, wrong, late;
    bool upper, lower;
    bool averaged;                           /* the stage gives the mean of its periods */
    double full, weak, most_in, amps, hours; /* as set */
    double hold;                             /* A that the coil shall have */
    double coil, from, share, owed;          /* A, V behind the coil, of the high side, A x periods */
    double into, warmth, drawn, ohms;        /* A into the battery, C above the air */
    nh_time tick, begun, few_since, rest_since;
    uint32_t ticks;
    int calm;
} chip;

static double between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

static double seconds(nh_time from, nh_time to) {
    return (double)(to - from) / (double)NH_S;
}

static int choice(nh_part *p, int pin) {
    double at = nh_volts(p, pin);
    return at < 0.2 ? 0 : at < 0.475 ? 1 : at < 0.75 ? 2 : 3;
}

static void draw(nh_part *p, chip *c, double amps) {
    double change = amps - c->drawn;
    if (change < 0.05 * c->drawn && change > -0.05 * c->drawn)
        return;
    c->drawn = amps;
    nh_tune(p, ELEM_SELF_AMPS, amps);
}

static void pass(nh_part *p, chip *c, double ohms) {
    double change = ohms - c->ohms;
    if (change < 0.02 * c->ohms && change > -0.02 * c->ohms)
        return;
    c->ohms = ohms;
    nh_tune(p, ELEM_PASS_OHMS, ohms);
}

static void share(nh_part *p, chip *c, double value) {
    double change = value - c->share;
    if (value != 1 && change < 0.0002 && change > -0.0002)
        return;
    c->share = value;
    nh_tune(p, ELEM_STAGE_DUTY, value);
}

static void stage(nh_part *p, chip *c, bool on) {
    if (c->on == on)
        return;
    c->on = on;
    nh_tune(p, ELEM_STAGE_ON, on);
}

static void balance(nh_part *p, chip *c, bool upper, bool lower) {
    if (c->upper != upper)
        nh_tune(p, ELEM_UPPER_CLOSED, upper);
    if (c->lower != lower)
        nh_tune(p, ELEM_LOWER_CLOSED, lower);
    c->upper = upper;
    c->lower = lower;
}

static void stop(nh_part *p, chip *c, mode mode) {
    stage(p, c, false);
    pass(p, c, CUT);
    balance(p, c, false, false);
    draw(p, c, 1e-3);
    c->mode = mode;
    c->into = c->hold = 0;
}

static void begin(nh_part *p, chip *c) {
    c->mode = CHARGES;
    c->hold = c->owed = c->into = c->coil = 0;
    c->trickles = c->flat = c->linear = true;
    c->few_since = nh_now(p);
    draw(p, c, QUIET[c->three]);
}

/* What the battery may have now. */
static double wanted(nh_part *p, chip *c, double out) {
    c->flat = out < FLAT + (c->flat ? 0.1 : 0);
    c->trickles = out < TRICKLES[c->three] + (c->trickles ? 0.1 : -0.1);
    if (c->flat)
        return FLAT_AMPS;
    if (c->trickles)
        return TRICKLE_AMPS;
    return nh_volts(p, PIN_NTC) < WARM ? c->amps / 2 : c->amps;
}

/* One period. The stage is an average or it switches: just before a period begins the coil has its mean current. */
static void step(nh_part *p, chip *c) {
    double in = nh_volts(p, PIN_VIN), sys = nh_volts(p, PIN_VSYS), out = nh_volts(p, PIN_VOUT);
    double want = wanted(p, c, out), coil = nh_amps(p, ELEMENT_SENSE);
    int calm = c->calm;
    c->calm = 0;
    if (in < c->weak - 0.15) {
        stop(p, c, WAITS);
        return;
    }
    /* What the high side lets through; at `pass` the ripple of the capacitors is in the way. */
    double given = c->linear ? nh_amps(p, ELEMENT_PASS) : c->on ? coil * c->share : 0;
    c->into += 0.2 * (given - c->into);
    c->high_too_much = sys > (c->high_too_much ? 1 : TOO_MUCH) * FULL[c->three];

    /* An input above the battery: nothing to step up. */
    c->linear = out < in - (c->linear ? 0.05 : 0.15);
    if (c->linear) {
        double across = sys - out, most = want < TRICKLE_AMPS ? want : TRICKLE_AMPS;
        share(p, c, 1);
        stage(p, c, true);
        pass(p, c, across > CLOSED * most ? across / most : CLOSED);
        c->hold = c->owed = 0;
        c->from = in;
        c->coil = coil;
        return;
    }
    pass(p, c, CLOSED);
    double rate = AMPS_GAIN * (want - c->into), other = VOLTS_GAIN * (c->full - out);
    rate = other < rate ? other : rate;
    other = VOLTS_GAIN * (in - c->weak);
    rate = other < rate ? other : rate;
    c->hold = c->high_too_much ? 0 : between(c->hold + rate * STEP, 0, COIL_MOST);

    /* Less than half of the ripple: some periods with that much, and pauses. Where the stage is an average, so are
     * they: without a ripple the coil may have any mean. LX lies between ground and VSYS then, on one of the two if it
     * switches. It lies there with an empty coil, too, which tells nothing. */
    if (c->on && c->share < 0.9 && coil > GIVES) {
        double lx = nh_volts(p, PIN_LX) / sys;
        c->averaged = lx > c->share / 2 && lx < (1 + c->share) / 2;
    }
    double half = sys > in ? in * (1 - in / sys) * STEP / HENRIES / 2 : 0,
           least = (c->averaged ? 0 : 1.1 * half) + 0.05;
    c->owed = between(c->owed + c->hold - (c->on ? coil : 0), -5 * half, 5 * half);
    bool on = !c->high_too_much && sys > out - 0.1 && (c->hold >= least || c->owed > (c->on ? 0 : 3 * half));
    if (on) {
        if (!c->on)
            c->from = in;
        else
            c->from += 0.3 * (c->share * sys + HENRIES * (coil - c->coil) / STEP - c->from);
        c->from = between(c->from, 0.7 * in, in);
        share(
            p, c,
            between((c->from - 0.4 * HENRIES * ((c->hold > least ? c->hold : least) - coil) / STEP) / sys, 0.05, 0.98));
    }
    bool steady = on && c->on && c->hold >= least && rate * STEP < CALM_AMPS && -rate * STEP < CALM_AMPS &&
                  coil - c->coil < CALM_COIL && c->coil - coil < CALM_COIL;
    c->calm = steady ? calm + 1 : 0;
    stage(p, c, on);
    c->coil = coil;
    double lost = TRANSITION / STEP * sys * (coil > 0 && on ? coil : 0);
    draw(p, c, QUIET[c->three] + lost / in);
}

/* The pins that resistors set. */
static void settings(nh_part *p, chip *c) {
    c->three = choice(p, PIN_CON_SEL) == 0;
    c->full = FULL[c->three] - LESS[choice(p, PIN_VSET)];
    c->weak = WEAK[choice(p, PIN_VIN_UVSET)];
    c->most_in = OVER[c->three][choice(p, PIN_VIN_OVSET)];
    c->hours = HOURS[choice(p, PIN_TIME_SET)];
    double at = nh_volts(p, PIN_ISET);
    double ohms = at < 0.999 ? SET_OHMS * at / (1 - at) : 1e9;
    c->amps = ohms > 1e6 ? 0 : SET_VOLTS / (ohms > 1 ? ohms : 1);
    if (c->amps > MOST_AMPS) {
        nh_fault(p, "%.0f ohm at ISET: that is more than the 1.5 A of the chip", ohms);
        c->amps = MOST_AMPS;
    }
}

/* The higher of two cells gives a part of its current away; to measure them it has to pause. */
static void look_at_cells(nh_part *p, chip *c) {
    int phase = (int)(c->ticks % 20);
    if (c->three || c->mode != CHARGES || c->trickles) {
        balance(p, c, false, false);
    } else if (phase == 18) {
        balance(p, c, false, false);
    } else if (phase == 19) {
        double low = nh_volts(p, PIN_VBATM) - nh_volts(p, PIN_VBAT_GND), high = nh_volts(p, PIN_VOUT) - low;
        /* Nobody between the cells: the pin floats. */
        bool there = low > 2.5 && high > 2.5;
        balance(p, c, there && high >= BALANCE && low < BALANCE, there && low >= BALANCE && high < BALANCE);
    }
}

static void look(nh_part *p, chip *c) {
    nh_time now = nh_now(p);
    double in = nh_volts(p, PIN_VIN), out = nh_volts(p, PIN_VOUT), ntc = nh_volts(p, PIN_NTC);
    settings(p, c);
    if (c->mode == CHARGES) {
        double coil = c->on ? c->coil : 0, passes = nh_volts(p, PIN_VSYS) - out;
        double loss = in * c->drawn + coil * coil * SWITCHES + (passes > 0 ? passes * c->into : 0);
        c->warmth += 0.1 * (THETA * loss - c->warmth);
    } else
        c->warmth -= 0.1 * c->warmth;
    double die = nh_ambient(p) + c->warmth;
    if (!c->too_hot && die > TOO_HOT)
        nh_note(p, "%.0f C inside: it stops", die);
    c->too_hot = die > (c->too_hot ? COOL : TOO_HOT);
    c->over = in > c->most_in - (c->over ? 0.3 : 0);
    bool enabled = nh_level(p, PIN_EN) && c->amps > 0;
    c->wrong = c->too_hot || c->over || c->late || ntc < HOT || ntc > COLD;
    if (!enabled) {
        c->late = false;
        c->begun = now;
    }
    bool may = enabled && !c->wrong && in > c->weak - (c->mode == WAITS ? 0 : 0.15);
    if (!may) {
        if (c->mode != WAITS)
            stop(p, c, WAITS);
    } else if (c->mode == WAITS) {
        c->begun = now;
        begin(p, c);
    } else if (c->mode == CHARGES) {
        if (c->into >= END_AMPS || out < c->full - 0.1)
            c->few_since = now;
        if (now - c->few_since >= END_TIME) {
            stop(p, c, RESTS);
            c->rest_since = now;
        } else if (c->hours > 0 && seconds(c->begun, now) > c->hours * 3600) {
            nh_note(p, "%.0f hours have passed: the charge ends", c->hours);
            c->late = true;
            stop(p, c, WAITS);
        }
    } else if (c->mode == RESTS && now - c->rest_since >= REST_TIME) {
        if (out >= c->full - 0.1)
            c->mode = FILLED;
        else
            begin(p, c);
    } else if (c->mode == FILLED && out < AGAIN[c->three]) {
        c->begun = now;
        begin(p, c);
    }
    look_at_cells(p, c);
    c->ticks++;
    bool charging = c->mode == CHARGES || c->mode == RESTS, blinks = enabled && c->wrong;
    nh_drive(p, PIN_LED, charging || (blinks && now / (NH_S / 2) % 2 == 0) ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_BAT_STAT, c->mode == FILLED || (charging && !c->trickles) ? NH_HIGH : NH_LOW);
}

static void next(nh_part *p, chip *c) {
    nh_time now = nh_now(p), early = PERIOD / 256;
    nh_time soon = ((now + early) / PERIOD + 1) * PERIOD - early;
    /* A battery that is full already takes nothing. */
    bool quiet = c->mode != CHARGES || (!c->on && !c->linear && c->hold <= 0 && nh_volts(p, PIN_VOUT) > c->full);
    bool calm = c->calm > CALM_PERIODS && nh_call_when(p, PIN_VIN, MOVES) && nh_call_when(p, PIN_VSYS, MOVES) &&
                nh_call_when(p, PIN_VOUT, MOVES);
    nh_wake_at(p, quiet || calm || soon > c->tick ? c->tick : soon);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    *c = (chip){.ohms = 1, .drawn = 1};
    if (!on)
        return;
    c->on = c->upper = c->lower = true;
    stop(p, c, WAITS);
    c->begun = nh_now(p);
    c->tick = nh_now(p) + TICK;
    nh_wake_at(p, c->tick);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->mode == CHARGES)
        step(p, c);
    if (nh_now(p) >= c->tick) {
        look(p, c);
        c->tick = nh_now(p) + TICK;
    }
    next(p, c);
}

const nh_model ip2326 = {
    .name = "ip2326",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
};
