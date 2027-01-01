/* TI BQ25185, after SLUSF65B, pages 6 to 21. The two ways of the current are regulators of the circuit whose limits are
 * set here; the one from the cell to SYS is a diode of the circuit that needs nobody and is there at once.
 *
 * Not in here: the pull-down of 20 ohm at SYS, of which the document does not say when it is closed; the limit against
 * too much voltage at SYS; the time that the die takes to become warm. */
#include "nh_model.h"

#define POLL (200 * NH_US)
#define TICKS(ms) ((ms) * 5) /* POLLs in this many milliseconds */

/* Without an input it only guards the cell, and then it looks when a voltage has moved. */
#define CALM_LOOKS 5
#define CALL_VOLTS 0.05 /* at most */
#define LINK_OHMS 0.108 /* from the cell to SYS: a current moves the voltage between them by so much */

#define PROBE_OHMS 1000.0
#define MAP_VOLTS 0.5 /* at ILIM/VSET, behind MAP_OHMS: how its resistor is read is an estimate */
#define MAP_OHMS 15e3
#define MAP_OPEN 180e3
#define MAP_SHORT 1.5e3
#define ISET_SHORT 264.0
#define ISET_OPEN 200e3 /* 1.5 mA with nothing there */
#define CHARGE_AMP_OHMS 300.0
#define TS_AMPS 38e-6

#define TRICKLE_BELOW 1.8
#define TRICKLE_UNTIL_LESS 0.2
#define TRICKLE_AMPS 7e-3
#define SLOW_BELOW 3.0
#define SLOW_UNTIL_LESS 0.1
#define SLOW_SHARE 0.2
#define END_SHARE 0.1
#define AGAIN_LESS 0.1
#define AGAIN_TICKS TICKS(50) /* and that of the end: estimates */
#define END_TICKS TICKS(25)
#define MORE_AMPS 20e-3 /* a POLL that the cell gets back what the device left it, an estimate */
#define SLOW_SECONDS 5400.0
#define ALL_SECONDS 21600.0

#define COLD 1.0075
#define COLD_UNTIL 0.82
#define HOT 0.115
#define HOT_UNTIL 0.135
#define PRESSED 0.09
#define LONG_PRESS TICKS(10000)

#define SHARED 0.1 /* SYS above the cell, below which the charge gives way */
#define SYS_SHORT 1.6
#define EMPTY 3.0
#define EMPTY_UNTIL 3.15
#define CELL_TRIP 3.13
#define TRIPS 5 /* of 4 to 7 */
#define LESS_FROM 100.0
#define TOO_HOT 150.0
#define THETA 68.3
#define BUSY_AMPS 0.75e-3
#define REST_AMPS 30e-6 /* as the element `rest` has it */

typedef enum phase { OFF, CHARGES, DONE, FAILED } phase;

/* Table 6-1. */
static const struct {
    double ohms, amps, full;
} MAP[] = {{130e3, 0.475, 4.1}, {100e3, 1.05, 4.1},  {75e3, 0.475, 4.4},  {56e3, 1.05, 4.4}, {43e3, 0.475, 4.35},
           {33e3, 1.05, 4.35},  {24e3, 0.09, 4.2},   {18e3, 0.475, 4.2},  {13e3, 1.05, 4.2}, {9.1e3, 0.475, 4.05},
           {6.8e3, 1.05, 4.05}, {5.1e3, 1.05, 3.65}, {3.6e3, 0.475, 3.6}, {2.4e3, 1.05, 3.6}};

typedef struct chip {
    bool good, too_high, wrong_ts, hot, trickles, slow, alone, disabled, pressed, factory, empty, latched, ce, shorted,
        rests;
    uint16_t good_ticks, high_ticks, end_ticks, again_ticks, short_ticks, off_ticks, tries, link_off, trips, hot_ticks,
        calm_looks;
    nh_time due; /* the next POLL */
    uint32_t press_ticks, window;
    double most, full, timer, input_most, granted, iset;
    phase phase;
} chip;

/* Resistance at a pin with a source behind `ohms`. */
static double resistance(nh_part *p, int pin, double source, double ohms) {
    double at = nh_volts(p, pin), found = source - at > 1e-5 ? ohms * at / (source - at) : 1e9;
    return found > 1 ? found : 1;
}

static bool lasts(uint16_t *count, bool now, unsigned ticks) {
    *count = now ? (uint16_t)(*count < ticks ? *count + 1 : ticks) : 0;
    return *count >= ticks;
}

static void go(chip *c, phase phase) {
    c->phase = phase;
    c->end_ticks = c->again_ticks = 0;
    c->timer = 0;
}

/* The resistor at ILIM/VSET, looked at when the input comes and when nCE goes low. */
static void look_at_map(nh_part *p, chip *c) {
    double ohms = resistance(p, PIN_ILIM_VSET, MAP_VOLTS, MAP_OHMS), least = 1e9;
    c->alone = ohms < MAP_SHORT;
    c->disabled = ohms > MAP_OPEN;
    c->most = 0.475;
    c->full = 4.2;
    for (unsigned i = 0; !c->alone && !c->disabled && i < sizeof MAP / sizeof *MAP; i++) {
        double off = ohms > MAP[i].ohms ? ohms / MAP[i].ohms : MAP[i].ohms / ohms;
        if (off < least) {
            least = off;
            c->most = MAP[i].amps;
            c->full = MAP[i].full;
        }
    }
    c->shorted = resistance(p, PIN_ISET, c->iset, PROBE_OHMS) < ISET_SHORT;
    if (c->alone)
        nh_note(p, "ILIM/VSET is at ground: the device lives on the cell alone");
    nh_tune(p, ELEM_PASS_VOLTS, c->full);
}

/* Section 6.3.1. */
static double input_floor(double bat) {
    return bat > 3.5 ? bat + 0.33 : 3.6;
}

/* Sections 6.3.4 and 6.3.7.1. Returns whether the way from IN to SYS may be open. */
static bool look_at_input(nh_part *p, chip *c, bool powered, double in, double bat) {
    if (in > 18.5)
        c->too_high = true, c->high_ticks = 0;
    else if (c->too_high && lasts(&c->high_ticks, in < 18, TICKS(30)))
        c->too_high = false, c->high_ticks = 0;
    bool fit = powered && !c->too_high && in > bat + (c->good ? 0.082 : 0.152) && (c->good || in > input_floor(bat));
    bool ce = nh_level(p, PIN_NCE), was = c->good;
    if (!fit) {
        c->good = false;
        c->good_ticks = 0;
    } else if (lasts(&c->good_ticks, true, TICKS(1))) {
        c->good = true;
    }
    if (c->good && (!was || (c->ce && !ce))) {
        look_at_map(p, c);
        c->latched = false;
        c->trips = c->link_off = 0;
        if (!was)
            c->input_most = 0.09, c->tries = c->off_ticks = c->short_ticks = 0, c->factory = false,
            c->slow = c->trickles = true;
        go(c, OFF);
    }
    if (c->ce != ce)
        c->press_ticks = 0;
    c->ce = ce;
    return c->good && !c->alone;
}

/* Section 6.3.7.5: 5 ms on and 0.2 ms off ten times, then nothing for 2 s. */
static bool sys_shorted(chip *c, bool open, double sys) {
    if (c->off_ticks) {
        c->off_ticks--;
        return true;
    }
    if (!lasts(&c->short_ticks, open && sys < SYS_SHORT, TICKS(5))) {
        if (sys >= SYS_SHORT)
            c->tries = 0;
        return false;
    }
    c->short_ticks = 0;
    c->tries = (uint16_t)(c->tries >= 9 ? 0 : c->tries + 1);
    c->off_ticks = (uint16_t)(c->tries ? 1 : TICKS(2000));
    return true;
}

/* What may be taken from the input: less when that would bring it below the floor. */
static double input_limit(chip *c, double in, double bat, double taken) {
    double step = (in - input_floor(bat)) * 0.1;
    if (step < 0 && c->input_most > taken)
        c->input_most = taken;
    c->input_most += step < -0.02 ? -0.02 : step > 10e-3 ? 10e-3 : step;
    c->input_most = c->input_most > c->most ? c->most : c->input_most < 1e-3 ? 1e-3 : c->input_most;
    return c->input_most;
}

/* The way from the cell to SYS, sections 6.3.7.2 and 6.3.7.3. */
static void guard(nh_part *p, chip *c, double bat, bool sys_off) {
    c->window -= c->window > 0;
    if (!c->window)
        c->trips = 0;
    if (c->link_off) {
        c->link_off--;
    } else if (nh_amps(p, ELEMENT_LINK) > CELL_TRIP) {
        c->link_off = TICKS(250);
        c->window = TICKS(2000);
        c->trips++;
        c->latched = c->latched || c->good || c->trips >= TRIPS;
        nh_note(p, c->latched ? "SYS drew more than 3.1 A from the cell: it is let go until the input comes anew"
                              : "SYS drew more than 3.1 A from the cell: it is let go for 250 ms");
    }
    /* What such a current takes from the cell for the moment does not count as empty. */
    if (!c->link_off)
        c->empty = bat < (c->empty ? EMPTY_UNTIL : EMPTY);
    nh_tune(p, ELEM_LINK_CLOSED, !c->empty && !c->link_off && !c->latched && !c->factory && !c->hot && !sys_off);
}

static void look_at_ts(chip *c, double ts, bool powered) {
    c->wrong_ts = powered && (c->wrong_ts ? ts < HOT_UNTIL || ts > COLD_UNTIL : ts < HOT || ts > COLD);
    if (!powered) {
        if (c->pressed)
            c->factory = true;
        c->press_ticks = 0;
        c->pressed = false;
    } else if (c->press_ticks < LONG_PRESS) {
        c->press_ticks = ts < PRESSED ? c->press_ticks + 1 : 0;
        c->pressed = c->press_ticks >= LONG_PRESS;
    }
}

/* What the cell gets. Returns whether it is charged. */
static bool charge(nh_part *p, chip *c, bool may, double most, double in, double sys, double bat) {
    double iset = resistance(p, PIN_ISET, c->iset, PROBE_OHMS), amps = nh_amps(p, ELEMENT_PASS);
    double used = nh_amps(p, ELEMENT_FRONT) - amps + nh_amps(p, ELEMENT_LINK);
    iset = iset > ISET_OPEN ? ISET_OPEN : iset;
    amps = amps > 0 ? amps : 0;
    if (!may)
        go(c, c->phase == FAILED ? FAILED : OFF);
    else if (c->phase == OFF)
        go(c, c->shorted ? FAILED : CHARGES);
    c->trickles = bat < TRICKLE_BELOW - (c->trickles ? 0 : TRICKLE_UNTIL_LESS);
    c->slow = bat < SLOW_BELOW - (c->slow ? 0 : SLOW_UNTIL_LESS);

    double full_amps = CHARGE_AMP_OHMS / iset, set = c->slow ? SLOW_SHARE * full_amps : full_amps;
    set = c->trickles ? TRICKLE_AMPS : set;
    /* The device first, then the warmth of the die. */
    double left = most * 0.99 - used, warm = (LESS_FROM - nh_ambient(p)) / THETA;
    double held = c->full <= 4.3 ? 4.5 : bat < 3.6 ? 3.8 : bat + 0.225, least = bat + SHARED, volts = held;
    left = left > 0 ? left : 0;
    if (left < set) {
        /* All that may come in does, and SYS falls to where that makes the die as warm as it may be, or to the least.
         */
        volts = used > 1e-3 ? (in * (used + left) - bat * left - warm) / used : least;
        volts = volts < least ? least : volts > held ? held : volts;
    }
    double cool = in - bat > 0.1 ? (warm - (in - volts) * used) / (in - bat) : set;
    bool limited = left < set || cool < set;
    double limit = left < cool || volts < held ? left : cool;
    limit = limited ? (limit > 0 ? limit : 0) : set;
    /* It gives way at once and comes back slowly. */
    limit = limit > c->granted + MORE_AMPS ? c->granted + MORE_AMPS : limit;
    c->granted = limit;

    if (c->phase == CHARGES && !c->wrong_ts) {
        c->timer += 200e-6;
        if (c->timer > (c->slow ? SLOW_SECONDS : ALL_SECONDS)) {
            nh_note(p, "the cell is not full after the longest time of a charge");
            go(c, FAILED);
        } else if (lasts(&c->end_ticks,
                         !c->slow && !limited && bat > c->full - AGAIN_LESS && amps < END_SHARE * full_amps,
                         END_TICKS)) {
            go(c, DONE);
        }
    } else if (c->phase == DONE && lasts(&c->again_ticks, bat < c->full - AGAIN_LESS, AGAIN_TICKS)) {
        go(c, CHARGES);
    }
    bool on = c->phase == CHARGES && !c->wrong_ts && limit > 0;
    nh_tune(p, ELEM_FILL_VOLTS, on ? 2 : 0);
    nh_tune(p, ELEM_PASS_LIMIT, limit > 1e-4 ? limit : 1e-4);
    nh_tune(p, ELEM_FRONT_VOLTS, on ? volts : held);

    double shown = on ? amps / CHARGE_AMP_OHMS * iset : 0, floor = 0.02;
    c->iset = shown > floor ? shown * (1 + PROBE_OHMS / iset) : floor;
    nh_tune(p, ELEM_ISET_VOLTS, c->iset);
    return on;
}

static double least(double a, double b) {
    return a < b ? a : b;
}

static double apart(double a, double b) {
    return a < b ? b - a : a - b;
}

/* Whether somebody else says when the input comes, the cell is empty or too much is drawn from it. */
static bool can_rest(nh_part *p, double in, double bat, bool powered) {
    double amps = CELL_TRIP - nh_amps(p, ELEMENT_LINK);
    /* Two pins make the voltage across the link, and each may move. */
    double way = least(least(amps * LINK_OHMS / 4, CALL_VOLTS), least(apart(bat, EMPTY), apart(bat, EMPTY_UNTIL)) / 2);
    return !powered && in < 2.5 && way > 1e-3 && nh_call_when(p, PIN_IN, 0.25) && nh_call_when(p, PIN_BAT, way) &&
           nh_call_when(p, PIN_SYS, way);
}

static void step(nh_part *p, void *state) {
    chip *c = state;
    /* A call that is left from a rest: the delays are counted in POLLs, and this is none. */
    if (!c->rests && nh_now(p) < c->due) {
        nh_wake_at(p, c->due);
        return;
    }
    double in = nh_volts(p, PIN_IN), sys = nh_volts(p, PIN_SYS), bat = nh_volts(p, PIN_BAT);
    double taken = nh_amps(p, ELEMENT_FRONT);
    bool powered = in > (c->good ? 2.7 : 3.0);
    nh_tune(p, ELEM_MAP_VOLTS, powered ? MAP_VOLTS : 0);
    nh_tune(p, ELEM_FROM_TS_AMPS, powered ? TS_AMPS : 0);
    bool open = look_at_input(p, c, powered, in, bat);
    look_at_ts(c, nh_volts(p, PIN_TS_MR), c->good);
    double die = nh_ambient(p) + THETA * (in - sys) * (taken > 0 ? taken : 0);
    /* The die takes some time for it: 10 ms, an estimate. */
    c->hot = lasts(&c->hot_ticks, die > (c->hot ? 135 : TOO_HOT), c->hot ? 1 : TICKS(10));
    bool shorted = sys_shorted(c, open && !c->hot, sys);
    open = open && !c->hot && !shorted;
    double most = open ? input_limit(c, in, bat, taken) : 0;
    nh_tune(p, ELEM_RUN_VOLTS, open ? 2 : 0);
    nh_tune(p, ELEM_FRONT_LIMIT, most > 1e-3 ? most : 1e-3);
    nh_load(p, PIN_IN, c->good ? BUSY_AMPS - REST_AMPS : 0);
    bool wants = open && !c->disabled && !c->ce;
    bool on = charge(p, c, wants, most, in, sys, bat);
    guard(p, c, bat, c->off_ticks > 1);
    /* Table 6-2: the first pin tells a fault, the second that it charges or that the fault stays. */
    bool stays = c->good && (c->alone || c->latched || c->phase == FAILED);
    bool passes = c->too_high || (c->good && (c->hot || shorted || (wants && c->wrong_ts)));
    nh_drive(p, PIN_STAT1, stays || passes ? NH_LOW : NH_Z);
    nh_drive(p, PIN_STAT2, stays || (on && !passes) ? NH_LOW : NH_Z);
    bool lasting = c->good || c->too_high || c->hot || c->good_ticks || c->hot_ticks || c->short_ticks ||
                   c->off_ticks || c->link_off || c->window;
    c->rests = lasts(&c->calm_looks, !lasting, CALM_LOOKS) && can_rest(p, in, bat, powered);
    c->due = nh_now(p) + POLL;
    nh_wake_at(p, c->rests ? NH_NEVER : c->due);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    c->iset = 0.02;
    c->full = 4.2;
    c->empty = c->slow = c->trickles = true;
    c->due = nh_now(p) + POLL;
    nh_wake_at(p, c->due);
}

const nh_model bq25185 = {
    .name = "bq25185",
    .state_size = sizeof(chip),
    .power = power,
    .wake = step,
};
