/* TI BQ24074, after the datasheet SLUS810K. The two ways of the current are regulators of the circuit whose
 * limits are set here; the one from the cell to OUT needs nobody and is there at once.
 *
 * Its sisters define the four numbers in which they differ, and the name, and read this file. TD of the one kind keeps
 * the charge going, SYSOFF of the other keeps the cell from OUT. */
#include "nh_model.h"

#ifndef MODEL
#define MODEL bq24074
#define OUT_VOLTS(bat) 4.4
#define OUT_SHARED(bat) 4.3
#define TOO_MANY_VOLTS 10.5
#define FEW_ENOUGH_VOLTS 10.325
#endif

#define POLL (200 * NH_US)
#define TICKS(ms) ((ms) * 5) /* POLLs in this many milliseconds */

/* Of the resistors. */
#define PROBE_OHMS 1000.0
#define TIMER_OHMS 47e3 /* TMR and its source, 1 V, are an estimate */
#define SHORT_OHMS 400.0
#define ISET_OPEN 100e3 /* an estimate */
#define CHARGE_AMP_OHMS 890.0
#define TRICKLE_AMP_OHMS 88.0
#define ISET_SHARE 400.0
#define PULL_AMPS 75e-6

#define MORE_AMPS 20e-3 /* a POLL that the cell gets back what the device left it, an estimate */

#define FULL 4.2
#define AGAIN 4.1
#define TRICKLE_BELOW 3.0
#define DEAD_BELOW 1.8
#define DEAD_AMPS 7.5e-3
#define TEST_AMPS 7.5e-3
#define START_AMPS 0.1
#define SHORTED_BELOW 0.9
#define LINK_DROP 0.25
#define TIRED 4.5 /* of the input, in the USB modes */
#define HOTTEST 125.0
#define TOO_HOT 155.0
#define THETA 44.5
#define RUN_AMPS 1.1e-3
#define REST_AMPS 41.3e-6 /* as the element `rest` has it */

typedef enum phase { OFF, CHARGES, DONE, TESTS, WAKES, FAILED } phase;

typedef struct chip {
    bool above, too_high, valid, started, cold_or_hot, refresh, trickles, linked, keeps, alone;
    uint16_t input_ticks, link_ticks, link_off, hot_ticks, end_ticks, again_ticks, trickle_ticks, fit_ticks;
    uint32_t phase_ticks;
    double timer;           /* s that count of the time allowed */
    double input_most;      /* A, with what the input can bear */
    double granted;         /* A that the cell may take */
    double iset, ilim, tmr; /* volts behind the pins */
    phase phase;
} chip;

/* Resistance at a pin with a source behind `ohms`. */
static double resistance(nh_part *p, int pin, double source, double ohms) {
    double at = nh_volts(p, pin);
    double found = source - at > 1e-5 ? ohms * at / (source - at) : 1e9;
    return found > 1 ? found : 1;
}

/* True after `ticks` in a row. */
static bool lasts(uint16_t *count, bool now, unsigned ticks) {
    *count = now ? (uint16_t)(*count < ticks ? *count + 1 : ticks) : 0;
    return *count >= ticks;
}

static void go(chip *c, phase phase) {
    c->phase = phase;
    c->phase_ticks = 0;
    c->end_ticks = c->again_ticks = 0;
    if (phase == CHARGES)
        c->timer = 0;
}

/* Input, sections 9.3.1 to 9.3.3. Returns whether the way from IN to OUT may be open. */
static bool look_at_input(nh_part *p, chip *c, double in, double bat) {
    c->above = in > (c->above ? 3.1 : 3.3) && in > bat + (c->valid ? 0.06 : 0.08);
    c->too_high = in > (c->too_high ? FEW_ENOUGH_VOLTS : TOO_MANY_VOLTS);
    bool fit = c->above && !c->too_high;
    if (!fit) {
        c->valid = c->started = false;
        c->input_ticks = 0;
    } else if (lasts(&c->input_ticks, true, 6)) {
#ifdef PIN_TD
        if (!c->valid)
            c->keeps = nh_level(p, PIN_TD);
#endif
        c->valid = true;
    }
    nh_drive(p, PIN_PGOOD, c->valid ? NH_LOW : NH_Z);
    return c->valid && !(nh_level(p, PIN_EN1) && nh_level(p, PIN_EN2));
}

/* What may be taken from the input. */
static double input_limit(nh_part *p, chip *c, double in, double out, double taken, double ilim_ohms) {
    bool en1 = nh_level(p, PIN_EN1), en2 = nh_level(p, PIN_EN2);
    double set = !en2 ? (en1 ? 0.475 : 0.095) : (ilim_ohms > 3130 ? 1525 : 1610) / ilim_ohms;
    set = set > 1.6 ? 1.6 : set;
    if (!c->started) {
        c->started = out > SHORTED_BELOW;
        c->input_most = START_AMPS;
        return set < START_AMPS ? set : START_AMPS;
    }
    if (en2) {
        c->input_most = set;
        return set;
    }
    /* Slower towards more, so that it finds the place at which the input stays at TIRED. */
    double step = (in - TIRED) * 0.1;
    if (step < 0 && c->input_most > taken)
        c->input_most = taken;
    c->input_most += step < -0.02 ? -0.02 : step > 2e-3 ? 2e-3 : step;
    c->input_most = c->input_most > set ? set : c->input_most < 1e-3 ? 1e-3 : c->input_most;
    return c->input_most;
}

/* Section 9.3.5: what it does next. `limited`: the cell gets less than is set. */
static void step(nh_part *p, chip *c, double bat, double amps, double set, bool limited) {
    double iset = resistance(p, PIN_ISET, c->iset, PROBE_OHMS), end = 0.1;
    bool small = !nh_level(p, PIN_EN1) && !nh_level(p, PIN_EN2);
    double end_amps = end * CHARGE_AMP_OHMS / iset * (small ? 1.0 / 3 : 1);
#ifdef PIN_ITERM
    double iterm = nh_volts(p, PIN_ITERM) / PULL_AMPS;
    if (iterm < 20e3)
        end_amps = (small ? 0.01 : 0.03) * iterm / iset;
#endif

    double tmr = resistance(p, PIN_TMR, 1, TIMER_OHMS), first = tmr > 200e3 ? 1800 : 48e-3 * tmr;
    c->phase_ticks++;
    switch (c->phase) {
    case CHARGES:
        if (!c->cold_or_hot)
            c->timer += 200e-6 * (limited && set > 0 ? amps / set : 1);
        if (!c->keeps && tmr > 1e3 && c->timer > (c->trickles ? first : 10 * first)) {
            nh_note(p, "the cell is not full in the time that TMR allows");
            go(c, FAILED);
        } else if (lasts(&c->end_ticks, !c->trickles && !limited && !c->cold_or_hot && bat > AGAIN && amps < end_amps,
                         TICKS(25))) {
            c->refresh = true;
            if (!c->keeps)
                go(c, DONE);
        }
        break;
    case DONE:
        if (c->again_ticks = (uint16_t)(bat < AGAIN ? c->again_ticks + 1 : 0), c->again_ticks >= TICKS(125) / 2)
            go(c, TESTS);
        break;
    case TESTS:
        if (bat < TRICKLE_BELOW)
            go(c, WAKES);
        else if (c->phase_ticks >= TICKS(250))
            go(c, CHARGES);
        break;
    case WAKES:
        if (c->phase_ticks >= TICKS(250))
            go(c, bat < AGAIN ? CHARGES : DONE);
        break;
    case OFF:
    case FAILED:
        break;
    }
}

static void charge(nh_part *p, chip *c, bool powered, double most, double in, double out, double bat) {
    double iset = resistance(p, PIN_ISET, c->iset, PROBE_OHMS), ilim = resistance(p, PIN_ILIM, c->ilim, PROBE_OHMS);
    double taken = nh_amps(p, ELEMENT_FRONT), amps = nh_amps(p, ELEMENT_PASS), helped = nh_amps(p, ELEMENT_LINK);
    amps = amps > 0 ? amps : 0;
    double used = taken - amps + helped, ts = nh_volts(p, PIN_TS);
    bool may = powered && c->started && !c->alone && !nh_level(p, PIN_CE) && iset < ISET_OPEN && ilim < ISET_OPEN;
    if (!may) {
        if (c->phase != OFF)
            go(c, OFF);
        c->refresh = false;
    } else if (c->phase == OFF) {
        go(c, CHARGES);
    }
    if (!powered)
        c->fit_ticks = 0, c->cold_or_hot = false;
    bool wrong = !powered ? false : c->cold_or_hot ? ts < 0.33 || ts > 1.8 : ts < 0.3 || ts > 2.1;
    wrong = wrong && !(c->keeps && ts > in - 0.2);
    c->cold_or_hot = lasts(&c->fit_ticks, wrong != c->cold_or_hot, TICKS(50)) ? wrong : c->cold_or_hot;
    if (lasts(&c->trickle_ticks, (bat < TRICKLE_BELOW) != c->trickles, TICKS(25)))
        c->trickles = !c->trickles;

    double set = bat < DEAD_BELOW ? DEAD_AMPS : (c->trickles ? TRICKLE_AMP_OHMS : CHARGE_AMP_OHMS) / iset;
    /* The device first, then the warmth of the die. */
    double left = most * 0.99 - used, warm = in - bat > 0.1 ? (HOTTEST - nh_ambient(p)) / THETA : 1e9;
    double cool = warm < 1e9 ? (warm - (in - out) * used) / (in - bat) : set;
    double limit = left < cool ? left : cool;
    bool limited = limit < set;
    limit = limited ? (limit > 0 ? limit : 0) : set;
    /* It gives way at once and comes back slowly: a single look at the currents while they change
     * must not take from the device what it needs. */
    limit = limit > c->granted + MORE_AMPS ? c->granted + MORE_AMPS : limit;
    c->granted = limit;
    step(p, c, bat, amps, set, limited);
    bool on = (c->phase == CHARGES && !c->cold_or_hot && limit > 0) || c->phase == WAKES;
    nh_tune(p, ELEM_FILL_VOLTS, on ? 2 : 0);
    nh_tune(p, ELEM_PASS_LIMIT, limit > 1e-4 ? limit : 1e-4);
    nh_tune(p, ELEM_FRONT_VOLTS, on && limited && left <= cool ? OUT_SHARED(bat) : OUT_VOLTS(bat));
    nh_tune(p, ELEM_TEST_AMPS, c->phase == TESTS ? TEST_AMPS : 0);
    bool lit = c->alone              ? powered && !nh_level(p, PIN_CE)
               : c->phase == CHARGES ? !c->refresh
                                     : c->phase == FAILED && c->phase_ticks / TICKS(250) % 2;
    nh_drive(p, PIN_CHG, lit ? NH_LOW : NH_Z);

    double shown = on ? amps / ISET_SHARE * iset : 0, floor = 0.02;
    c->iset = iset < ISET_OPEN && shown > floor ? shown * (1 + PROBE_OHMS / iset) : floor;
    nh_tune(p, ELEM_ISET_VOLTS, c->iset);
}

/* The way from the cell lets go of a short circuit, and tries again after 60 ms. */
static void guard(nh_part *p, chip *c, double bat, double out) {
#ifdef PIN_SYSOFF
    if (nh_level(p, PIN_SYSOFF) != c->alone) {
        c->alone = !c->alone;
        c->link_off = c->link_ticks = 0;
        nh_tune(p, ELEM_LINK_CLOSED, !c->alone);
    }
    if (c->alone)
        return;
#endif
    if (c->link_off) {
        if (--c->link_off == 0)
            nh_tune(p, ELEM_LINK_CLOSED, 1);
    } else if (lasts(&c->link_ticks, bat - out > LINK_DROP, 2)) {
        nh_note(p, "OUT draws more than the cell can give: it is let go for 60 ms");
        nh_tune(p, ELEM_LINK_CLOSED, 0);
        c->link_off = TICKS(60);
        c->link_ticks = 0;
    }
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    c->iset = 0.02;
    c->ilim = 0.5; /* an estimate */
    nh_tune(p, ELEM_TMR_VOLTS, 1);
    nh_wake_at(p, nh_now(p) + POLL);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    double in = nh_volts(p, PIN_IN), out = nh_volts(p, PIN_OUT), bat = nh_volts(p, PIN_BAT);
    bool powered = look_at_input(p, c, in, bat);
    nh_tune(p, ELEM_ILIM_VOLTS, powered ? c->ilim : 0);
    nh_tune(p, ELEM_FROM_TS_AMPS, powered ? PULL_AMPS : 0);
#ifdef PIN_ITERM
    nh_tune(p, ELEM_FROM_ITERM_AMPS, powered ? PULL_AMPS : 0);
#endif
    double ilim = resistance(p, PIN_ILIM, c->ilim, PROBE_OHMS), taken = nh_amps(p, ELEMENT_FRONT);
    bool shorted = powered && !c->started && c->input_ticks >= 6 && nh_volts(p, PIN_ILIM) > 1e-3 &&
                   (ilim < SHORT_OHMS || resistance(p, PIN_ISET, c->iset, PROBE_OHMS) < SHORT_OHMS);
    if (powered && nh_ambient(p) + THETA * (in - out) * taken > TOO_HOT) {
        nh_note(p, "the die is above 155 C: the input is let go");
        c->hot_ticks = TICKS(10);
        c->started = false;
    }
    c->hot_ticks -= c->hot_ticks > 0;
    powered = powered && !shorted && !c->hot_ticks;
    double most = powered ? input_limit(p, c, in, out, taken, ilim) : 0;
    nh_tune(p, ELEM_RUN_VOLTS, powered ? 2 : 0);
    nh_tune(p, ELEM_FRONT_LIMIT, most > 1e-3 ? most : 1e-3);
    nh_load(p, PIN_IN, powered ? RUN_AMPS - REST_AMPS : 0);
    charge(p, c, powered, most, in, out, bat);
    guard(p, c, bat, out);
    nh_wake_at(p, nh_now(p) + POLL);
}

#define NAME(symbol) #symbol
#define NAMED(symbol) NAME(symbol)

const nh_model MODEL = {
    .name = NAMED(MODEL),
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
};
