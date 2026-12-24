/* BQ7791504, after ZHCSHU6J. All voltages count from its own VSS, which in a stack is not ground. */
#include "nh_model.h"

#define OVER 4.275
#define OVER_BACK 4.175
#define FULL 4.225
#define UNDER 2.0
#define UNDER_BACK 2.2
#define START 3.5
#define STEP 0.05
#define FLOWS 1.875e-3 /* between SRP and SRN */
#define STILL_FLOWS 0.625e-3

#define HOLD_OFF (5 * NH_MS)
#define FAULT_TIME NH_S
#define CTR_TIME (8 * NH_MS)
#define CBI_TIME (100 * NH_MS)
#define SLEEP_TIME (4500 * NH_MS)
#define WAKE_TIME (10 * NH_MS)
#define CCFG_TIME (6 * NH_MS)
#define ROUND (4 * NH_MS)
#define FAST_ROUND (1200 * NH_US) /* tSTATE */
#define LOOK (52 * NH_MS)
#define BLEED (469 * NH_MS) /* 90 % of 521 ms */

typedef struct timer {
    nh_time since;
    bool is, wants;
} timer;

typedef struct chip {
    nh_time ready, looked, open_until, bleeds_until, last;
    nh_time counts_over[5], counts_under[5]; /* up while a cell is beyond, down while it is not */
    timer chg, dsg, balance, sleep, cells_low, cells_high;
    uint8_t over, under; /* a bit for each cell */
    uint8_t bleeding;
    bool even; /* whose turn it is */
    bool told_over, told_under;
    int8_t flows; /* 1 into the pack, -1 out of it */
} chip;

static double at(nh_part *p, int pin) {
    return nh_volts(p, pin) - nh_volts(p, PIN_VSS);
}

/* True once `now` has been so for `time`. */
static bool after(nh_part *p, timer *t, bool now, nh_time on, nh_time off) {
    if (now != t->wants) {
        t->wants = now;
        t->since = nh_now(p);
    }
    if (t->is != now && nh_now(p) - t->since >= (now ? on : off))
        t->is = now;
    return t->is;
}

/* Down at VSS, or above VDD as in a stack. */
static bool allowed(nh_part *p, int pin) {
    double volts = at(p, pin);
    return volts < 0.6 || volts > at(p, PIN_VDD) + 2.2;
}

static unsigned cells(nh_part *p, chip *c) {
    double part = at(p, PIN_CCFG) / (at(p, PIN_AVDD) + 1e-9);
    bool three = after(p, &c->cells_low, part < 0.1, CCFG_TIME, CCFG_TIME);
    bool four = after(p, &c->cells_high, part > 0.65, CCFG_TIME, CCFG_TIME);
    return three ? 3 : four ? 4 : 5;
}

static void bleed(nh_part *p, chip *c, unsigned which) {
    static const int BLEED_OF[] = {ELEM_BLEED1_CLOSED, ELEM_BLEED2_CLOSED, ELEM_BLEED3_CLOSED, ELEM_BLEED4_CLOSED,
                                   ELEM_BLEED5_CLOSED};
    c->bleeding = (uint8_t)which;
    for (unsigned i = 0; i < 5; i++)
        nh_tune(p, BLEED_OF[i], which >> i & 1);
}

static nh_time count(nh_time counted, bool beyond, nh_time passed) {
    if (beyond)
        return counted + passed < FAULT_TIME ? counted + passed : FAULT_TIME;
    return counted > passed ? counted - passed : 0;
}

/* An upper one has no shunt; it is known by the 10 Mohm at OCDP, and CBI tells it that the pack is charged. */
static bool charges(nh_part *p, const chip *c) {
    double part = at(p, PIN_OCDP) / (at(p, PIN_AVDD) + 1e-9);
    return c->flows > 0 || (part > 0.25 && part < 0.75);
}

/* A sample beyond the limit counts for what has passed since the last one. */
static void look(nh_part *p, chip *c, unsigned n, bool balances) {
    static const int VC[] = {PIN_VC0, PIN_VC1, PIN_VC2, PIN_VC3, PIN_VC4, PIN_VC5};
    nh_time passed = nh_now(p) - c->looked;
    double volts[5], least = 10;
    c->looked = nh_now(p);
    for (unsigned i = 0; i < n; i++) {
        unsigned bit = 1u << i;
        volts[i] = nh_volts(p, VC[i + 1]) - nh_volts(p, VC[i]);
        least = volts[i] < least ? volts[i] : least;
        bool was_over = c->over & bit, was_under = c->under & bit;
        bool over = was_over ? volts[i] < OVER_BACK : volts[i] > OVER;
        bool under = was_under ? volts[i] > UNDER_BACK : volts[i] < UNDER;
        c->counts_over[i] = count(c->counts_over[i], over, passed);
        c->counts_under[i] = count(c->counts_under[i], under, passed);
        if (c->counts_over[i] >= FAULT_TIME) {
            c->over ^= bit;
            c->counts_over[i] = 0;
            if (c->over & bit && !c->told_over) {
                nh_note(p, "cell %u has more than %.3f V: CHG goes off", i + 1, OVER);
                c->told_over = true;
            }
        }
        if (c->counts_under[i] >= FAULT_TIME) {
            c->under ^= bit;
            c->counts_under[i] = 0;
            if (c->under & bit && !c->told_under) {
                nh_note(p, "cell %u has less than %.0f V: DSG goes off", i + 1, UNDER);
                c->told_under = true;
            }
        }
    }

    unsigned which = 0;
    if (balances && !c->under) {
        double low = START;
        while (low + STEP <= least)
            low += STEP;
        for (unsigned i = 0; i < n; i++) {
            bool high = least >= START && charges(p, c) && !c->over && volts[i] > low + STEP;
            if (high || (c->over >> i & 1 && volts[i] > FULL))
                which |= 1u << i;
        }
        /* Two neighbours never at once: that would double the voltage at one pair of resistors. */
        unsigned mine = c->even ? 0x0a : 0x15;
        if (which & mine && which & ~mine)
            c->even = !c->even;
        which &= which & mine ? mine : ~mine;
    }
    bleed(p, c, which);
    c->bleeds_until = nh_now(p) + (which ? BLEED : 0);
}

static void drive(nh_part *p, bool charge, bool discharge, bool awake, bool balances) {
    nh_tune(p, ELEM_CHGON_CLOSED, charge);
    nh_tune(p, ELEM_CHGOFF_CLOSED, !charge);
    nh_tune(p, ELEM_DSGON_CLOSED, discharge);
    nh_tune(p, ELEM_DSGOFF_CLOSED, !discharge);
    nh_tune(p, ELEM_AWAKE_CLOSED, awake);
    nh_tune(p, ELEM_BELOW_CLOSED, balances);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    *c = (chip){0};
    drive(p, false, false, on, false);
    bleed(p, c, 0);
    nh_tune(p, ELEM_OWN_AMPS, on ? 8e-6 : 0.5e-6);
    if (!on) {
        nh_wake_at(p, NH_NEVER);
        return;
    }
    /* It begins as if every cell had been too high. */
    c->over = 0x1f;
    c->ready = nh_now(p) + HOLD_OFF;
    c->looked = c->ready;
    nh_wake_at(p, c->ready);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    unsigned n = cells(p, c);
    if (now < c->ready + CCFG_TIME) {
        nh_wake_at(p, now + ROUND);
        after(p, &c->chg, allowed(p, PIN_CTRC), CTR_TIME, CTR_TIME);
        after(p, &c->dsg, allowed(p, PIN_CTRD), CTR_TIME, CTR_TIME);
        c->looked = now;
        return;
    }
    c->over &= (1u << n) - 1;
    c->under &= (1u << n) - 1;

    double flow = nh_volts(p, PIN_SRP) - nh_volts(p, PIN_SRN);
    if (c->flows)
        c->flows = flow * c->flows > STILL_FLOWS ? c->flows : 0;
    if (!c->flows)
        c->flows = flow > FLOWS ? 1 : flow < -FLOWS ? -1 : 0;

    bool open = at(p, PIN_PRES) < 1.5;
    nh_tune(p, ELEM_WEAK_CLOSED, open);
    bool asleep = after(p, &c->sleep, open && !c->over && !c->under, SLEEP_TIME, WAKE_TIME);
    if (asleep) {
        drive(p, false, false, false, false);
        bleed(p, c, 0);
        nh_tune(p, ELEM_OWN_AMPS, 2e-6);
        c->looked = now;
        nh_wake_at(p, now + ROUND);
        return;
    }

    bool balances = after(p, &c->balance, at(p, PIN_CBI) < 0.5, CBI_TIME, CBI_TIME);
    /* The pins need a moment after the bleeders before they show the cells. */
    if (c->bleeding && now >= c->bleeds_until)
        bleed(p, c, 0);
    else if (!c->bleeding && now - (c->bleeds_until > c->looked ? c->bleeds_until : c->looked) >= LOOK)
        look(p, c, n, balances);

    bool charge = after(p, &c->chg, allowed(p, PIN_CTRC), CTR_TIME, CTR_TIME) && !c->over;
    bool discharge = after(p, &c->dsg, allowed(p, PIN_CTRD), CTR_TIME, CTR_TIME) && !c->under;
    bool one = charge != discharge;
    if (one) {
        charge |= c->flows < 0;
        discharge |= c->flows > 0;
    }
    drive(p, charge, discharge, true, balances && charges(p, c) && !c->over && !c->under);
    nh_tune(p, ELEM_OWN_AMPS, c->bleeding ? 48e-6 : one ? 10e-6 : 8e-6);
    nh_wake_at(p, now + (one ? FAST_ROUND : ROUND));
}

const nh_model bq77915 = {
    .name = "bq77915",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
};
