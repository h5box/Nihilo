/* A lithium pouch behind a protection of its own: two transistors in the negative lead. */
#include "nh_model.h"

#define EMPTY 3.0
#define EMPTY_SPREAD 0.05
#define FULL 4.28
#define FULL_SPREAD 0.025
#define FULL_OVER 4.10 /* an estimate */
#define MOST_AMPS 2.5  /* the middle of 1 to 4 A */
#define AMPS_SPREAD 1.5
#define SHORT_AMPS 10.0    /* an estimate */
#define CHARGER_VOLTS 0.1  /* so far below the cell a charger pulls MINUS */
#define CHARGE_AMPS 0.5    /* 1 C, "quick charge" */
#define COLDEST_CHARGE 0.0 /* C, and the next: where its maker allows a charge */
#define WARMEST_CHARGE 45.0
#define CHARGED_AMPS 0.01 /* less is leakage of what lies beside it; an estimate */
/* What the package says of the two resistors that show the voltages. */
#define SELF_OHMS 1e6
#define SENSE_OHMS 100e6
#define STEP (200 * NH_US)
/* Delays in steps. */
enum { FULL_LATE = 6000, EMPTY_LATE = 750, AMPS_LATE = 40, SHORT_LATE = 2, CHARGE_LATE = 500 };

typedef struct guard {
    bool full, empty, over, said, said_air;
    uint16_t full_for, empty_for, over_for, short_for, charged_for, air_for;
} guard;

/* Counts how long `seen` lasts; true when that is long enough. */
static bool lasts(uint16_t *count, bool seen, uint16_t steps) {
    *count = seen ? (uint16_t)(*count < steps ? *count + 1 : steps) : 0;
    return *count >= steps;
}

static void show(nh_part *p, const guard *g) {
    nh_tune(p, ELEM_GIVE_CLOSED, !g->empty && !g->over);
    nh_tune(p, ELEM_TAKE_CLOSED, !g->full);
    nh_tune(p, ELEM_BACK_CLOSED, g->over);
}

static void plug(nh_part *p) {
    nh_tune(p, ELEM_PLUG_CLOSED, nh_stimulus(p, STIM_CONNECTED) > 0.5);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    *(guard *)state = (guard){0};
    show(p, state);
    plug(p);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void wake(nh_part *p, void *state) {
    guard *g = state, before = *g;
    double more = nh_stimulus(p, STIM_DEVIATION);
    /* From plus to minus inside: what goes into it. */
    double into = nh_amps(p, ELEMENT_CELL);
    double cell = nh_amps(p, ELEMENT_SELF) * SELF_OHMS;
    double minus = nh_amps(p, ELEMENT_SENSE) * SENSE_OHMS;
    bool charger = into > 1e-3 || minus < -CHARGER_VOLTS;

    double full = FULL + FULL_SPREAD * more;
    if (lasts(&g->full_for, cell > full, FULL_LATE))
        g->full = true;
    else if (cell < FULL_OVER || (cell < full && into < -1e-3))
        g->full = false;
    double empty = EMPTY + EMPTY_SPREAD * more;
    if (lasts(&g->empty_for, cell < empty && !charger, EMPTY_LATE))
        g->empty = true;
    else if (charger && cell > empty)
        g->empty = false;
    bool shorted = lasts(&g->short_for, -into > SHORT_AMPS, SHORT_LATE);
    if (lasts(&g->over_for, -into > MOST_AMPS + AMPS_SPREAD * more, AMPS_LATE) || shorted)
        g->over = true;
    else if (minus < CHARGER_VOLTS)
        g->over = false;
    if (g->full != before.full || g->empty != before.empty || g->over != before.over)
        show(p, g);

    if (lasts(&g->charged_for, into > 1.05 * CHARGE_AMPS, CHARGE_LATE) && !g->said) {
        nh_fault(p, "%.2f A charge a cell that bears %.1f A: it swells", into, CHARGE_AMPS);
        g->said = true;
    }
    double air = nh_ambient(p);
    bool wrong_air = air < COLDEST_CHARGE || air > WARMEST_CHARGE;
    if (lasts(&g->air_for, into > CHARGED_AMPS && wrong_air, CHARGE_LATE) && !g->said_air) {
        nh_fault(p, "charged with %.2f A at %.0f C, and its maker allows that from %.0f to %.0f C", into, air,
                 COLDEST_CHARGE, WARMEST_CHARGE);
        g->said_air = true;
    }
    nh_wake_at(p, nh_now(p) + STEP);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    guard *g = state;
    plug(p);
    /* A charger has filled it, and that has woken the protection. */
    if (index == STIM_CHARGE && value > 0.01 && g->empty) {
        g->empty = false;
        show(p, g);
    }
}

const nh_model lp503035 = {
    .name = "lp503035",
    .state_size = sizeof(guard),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
