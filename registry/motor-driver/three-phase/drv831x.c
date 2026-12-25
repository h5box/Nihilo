/* TI DRV8316C (SLVSH07, December 2022), set over SPI, and DRV8317H (SLVSGT3, December 2022), set by
 * levels at its pins: three half bridges that measure the current through their low sides. Numbers
 * in brackets are sections, the same in both documents; numbers of the electrical characteristics
 * are typical values.
 *
 * Not in here: the temperature, and with it its warning and shutdown (the check of the ratings
 * tells of that); the slopes of the outputs, though dead time and delay follow the slew rate that is
 * chosen; the errors of the amplifiers; in the DRV8316C the rectification that EN_ASR and EN_AAR
 * switch on and the delay compensation (a note says so when firmware does), the ripple of the buck
 * regulator, which gives its mean voltage here, and its feeding of AVDD, which always comes from VM. */
#include "model/flying/flying.h"
#include "phases.h"
#include <math.h>

#ifdef PIN_NSCS
#define BY_SPI 1
#define NAME "drv8316c"
#define REFERENCE PIN_VREF_ILIM
#define AMPERES_AWAKE 10e-3
#define AMPERES_ASLEEP 1.5e-6
#define SLEEPS (120 * NH_US)
#define PULSE_LEAST (20 * NH_US)
#define PULSE_MOST (40 * NH_US)
#define PUMP_LOW 2.4
#define PUMP_BACK 2.5
#define AVDD_LOW 2.65
#else
#define BY_SPI 0
#define NAME "drv8317h"
#define REFERENCE PIN_CSAREF
#define AMPERES_AWAKE 10e-3
#define AMPERES_ASLEEP 1.7e-6
#define SLEEPS (100 * NH_US)
#define PULSE_LEAST (15 * NH_US)
#define PULSE_MOST (50 * NH_US)
#define PUMP_LOW 2.6
#define PUMP_BACK 2.8
#define AVDD_LOW 2.7
#endif
#define WAKES NH_MS
#define RETRY (5 * NH_MS)

static const leg LEGS[PHASES] = {{ELEM_HA_CLOSED, ELEM_LA_CLOSED, PIN_OUTA, PIN_PGND},
                                 {ELEM_HB_CLOSED, ELEM_LB_CLOSED, PIN_OUTB, PIN_PGND},
                                 {ELEM_HC_CLOSED, ELEM_LC_CLOSED, PIN_OUTC, PIN_PGND}};
static const int INH[PHASES] = {PIN_INHA, PIN_INHB, PIN_INHC}, INL[PHASES] = {PIN_INLA, PIN_INLB, PIN_INLC};
static const int SENSED[PHASES] = {ELEM_SO_A_VOLTS, ELEM_SO_B_VOLTS, ELEM_SO_C_VOLTS};

/* Dead time and delay for each of the four slew rates, in nanoseconds [7.5]. */
static const uint16_t DEAD[2][4] = {{575, 325, 250, 250}, {1800, 1100, 650, 500}};
static const uint16_t DELAY[2][4] = {{1300, 800, 450, 425}, {2000, 1200, 800, 650}};

enum { IC_STAT, STAT1, STAT2, CTRL1, CTRL2, CTRL3, CTRL4, CTRL5, CTRL6, CTRL10 = 12, REGISTERS };
/* IC_STAT */
enum { BK_FLT = 1 << 6, SPI_FLT = 1 << 5, OCP = 1 << 4, NPOR = 1 << 3, OVP = 1 << 2, FAULT = 1 };
/* STAT2 */
enum { BUCK_UV = 1 << 4, VCP_UV = 1 << 3, SPI_PARITY = 1 << 2, SPI_SCLK_FLT = 1 << 1, SPI_ADDR_FLT = 1 };
/* CTRL3, CTRL4, CTRL5 and CTRL6 */
enum { DUTY_40K = 1 << 4, OVP_SEL = 1 << 3, OVP_EN = 1 << 2, SPI_FLT_REP = 1 << 1 };
enum { DRV_OFF = 1 << 7, OCP_CBC = 1 << 6, OCP_RETRY = 1 << 3, OCP_LVL = 1 << 2 };
enum { ILIM_RECIR = 1 << 6, RECTIFIES = 3 << 2 };
enum { LATCHED, RETRIES, REPORTS, IGNORES };

typedef enum { ASLEEP, WAKING, READY } mode;

typedef struct drv {
    phases phases;
    guard guard;
    mode mode;
    nh_time until;  /* the end of WAKING */
    nh_time low_at; /* since when nSLEEP is low, or NH_NEVER */
    uint8_t reg[REGISTERS];
    double gain;
    bool three, limits; /* one input for each phase; a current limit instead of the amplifiers */
    bool stopped;       /* after a fault */
    nh_time retry_at;   /* or NH_NEVER */
    bool pump_low, too_high;
    flying flying;
    uint8_t high; /* the INHx, one bit each */
    uint8_t limited, whole;
    double shown[PHASES]; /* at SOx */
    nh_time beat_at;
    bool first_look; /* at the line nFAULT, once after power up */

    double buck, correction; /* volts */
    bool buck_up;
    nh_time buck_at;

    uint16_t in, out;
    uint8_t bits;
    bool selected, locked;
    nh_time clock_at;
    ignored ignored;
} drv;

static void show(nh_part *p, drv *d) {
    if (d->reg[IC_STAT] & ~(NPOR | FAULT))
        d->reg[IC_STAT] |= FAULT;
    else
        d->reg[IC_STAT] &= (uint8_t)~FAULT;
    bool told = d->stopped || d->pump_low || d->too_high || d->reg[IC_STAT] & OCP;
    if (BY_SPI) {
        bool again = !d->stopped && (d->reg[CTRL4] & 3) == RETRIES;
        told = (d->reg[IC_STAT] & OCP && !again) || d->stopped || d->pump_low || d->too_high ||
               (d->reg[STAT2] & BUCK_UV && !d->buck_up) ||
               (d->reg[IC_STAT] & SPI_FLT && !(d->reg[CTRL3] & SPI_FLT_REP));
    }
    nh_drive(p, PIN_NFAULT, d->mode == WAKING || told ? NH_LOW : NH_HIGH);
}

static void clear_faults(drv *d) {
    d->reg[IC_STAT] = NPOR;
    d->reg[STAT1] = d->reg[STAT2] = 0;
    d->stopped = false;
    d->retry_at = NH_NEVER;
}

/* From the registers to what the chip does. The DRV8317H has filled a few of them from its pins. */
static void set_up(drv *d) {
    static const double GAIN[2][4] = {{0.25, 0.5, 1, 2}, {0.15, 0.3, 0.6, 1.2}};
    static const uint16_t DEGLITCH[4] = {200, 600, 1250, 1600};
    unsigned slew = d->reg[CTRL2] >> 3 & 3, how = d->reg[CTRL2] >> 1 & 3;
    d->gain = GAIN[BY_SPI][d->reg[CTRL5] & 3];
    d->three = how & 2;
    d->limits = how & 1;
    d->guard = (guard){
        .delay = DELAY[BY_SPI][slew] * NH_NS,
        .dead = DEAD[BY_SPI][slew] * NH_NS,
        .blank = BY_SPI ? 0 : 700 * NH_NS,
        .deglitch = BY_SPI ? DEGLITCH[d->reg[CTRL4] >> 4 & 3] * NH_NS : 600 * NH_NS,
        .trip = !BY_SPI                          ? 9.5
                : (d->reg[CTRL4] & 3) == IGNORES ? 0
                : d->reg[CTRL4] & OCP_LVL        ? 24
                                                 : 16,
    };
}

#if !BY_SPI
/* [7.5], four-level inputs, shares of AVDD. */
static uint8_t level(nh_part *p, int pin) {
    double all = nh_volts(p, PIN_AVDD), share = all > 1 ? nh_volts(p, pin) / all : 0;
    return share < 0.235 ? 0 : share < 0.575 ? 1 : share < 0.925 ? 2 : 3;
}
#endif

static void rails(nh_part *p, drv *d, bool on) {
    nh_load(p, PIN_VM, on ? AMPERES_AWAKE : AMPERES_ASLEEP);
    nh_tune(p, ELEM_ON_VOLTS, on ? 5 : 0);
    nh_tune(p, ELEM_PUMP_VOLTS, 0);
    if (on)
        flying_begin(p, &d->flying, ELEM_LIFT_VOLTS);
    else
        flying_end(p, &d->flying, ELEM_LIFT_VOLTS);
    for (int k = 0; k < PHASES; k++) {
        nh_tune(p, SENSED[k], 0);
        d->shown[k] = 0;
    }
#if BY_SPI
    nh_tune(p, ELEM_BUCK_VOLTS, 0);
    nh_tune(p, ELEM_BUCK_OHMS, 1e6);
    nh_tune(p, ELEM_BUCK_IN_AMPS, 0);
#endif
}

static void sleep(nh_part *p, drv *d) {
    phases_off(p, LEGS, &d->phases);
    d->mode = ASLEEP;
    rails(p, d, false);
    show(p, d);
}

static void wake_up(nh_part *p, drv *d) {
    static const uint8_t DEFAULTS[REGISTERS] = {[CTRL2] = 0x60, [CTRL3] = 0x46, [CTRL4] = 0x10};
    for (int r = 0; r < REGISTERS; r++)
        d->reg[r] = DEFAULTS[r];
    d->stopped = d->locked = d->pump_low = d->too_high = d->buck_up = d->selected = false;
    d->limited = 0;
    d->retry_at = NH_NEVER;
    d->buck = d->correction = 0;
    d->mode = WAKING;
    d->until = nh_now(p) + WAKES;
    rails(p, d, true);
    set_up(d);
    show(p, d);
}

#if BY_SPI
/* The mean of what the switching node gives: what the feedback asks for, and what is lost on the
 * way to it, found by integrating. Two ohms are the transistor's, after the voltage that the
 * datasheet gives for a low supply. The time of the integrator is an estimate. */
static void regulate(nh_part *p, drv *d) {
    static const double VOLTS[4] = {3.3, 5, 4, 5.7}, RISEN[4] = {2.8, 4.4, 2.8, 4.4};
    const double step = 10e-6, ohms = 2;
    unsigned chosen = d->reg[CTRL6] >> 1 & 3;
    bool on = !(d->reg[CTRL6] & 1);
    if (nh_now(p) < d->buck_at)
        return;
    d->buck_at = nh_now(p) + 10 * NH_US;
    double back = nh_volts(p, PIN_FB_BK), node = nh_volts(p, PIN_SW_BK), supply = nh_volts(p, PIN_VM);
    double wanted = VOLTS[chosen], most = d->reg[CTRL6] & 1 << 3 ? 0.15 : 0.6;
    double amps = on ? (d->buck - node) / ohms : 0;
    if (back > 0.8 * wanted)
        d->correction += (wanted - back) * step / 1e-3;
    d->buck = back < 0.9 * wanted ? supply : wanted + d->correction;
    if (d->buck > node + most * ohms)
        d->buck = node + most * ohms;
    if (d->buck > supply)
        d->buck = supply;
    if (!on)
        d->correction = 0;
    nh_tune(p, ELEM_BUCK_VOLTS, on ? d->buck : 0);
    nh_tune(p, ELEM_BUCK_OHMS, on ? ohms : 1e6);
    /* [11.3]: nine tenths of the power arrive. */
    nh_tune(p, ELEM_BUCK_IN_AMPS, amps > 0 && supply > 1 ? amps * node / 0.9 / supply : 0);

    bool up = back > RISEN[chosen] - (d->buck_up ? 0.2 : 0);
    if (d->mode == READY && on && !up && !(d->reg[STAT2] & BUCK_UV)) {
        nh_note(p, "the buck regulator gives %.1f V: too little for its %.1f V", back, wanted);
        d->reg[STAT2] |= BUCK_UV;
        d->reg[IC_STAT] |= BK_FLT;
    }
    d->buck_up = up || !on;
}
#endif

static void watch_supplies(nh_part *p, drv *d) {
    double supply = nh_volts(p, PIN_VM), pump = nh_volts(p, PIN_CP) - supply;
    /* 34 V and 22 V, a volt back [7.5]. */
    double most = !BY_SPI ? 22 : !(d->reg[CTRL3] & OVP_EN) ? 1e9 : d->reg[CTRL3] & OVP_SEL ? 22 : 34;
    bool low = pump<(d->pump_low ? PUMP_BACK : PUMP_LOW), high = supply>(d->too_high ? most - 1 : most);
    if (low && !d->pump_low) {
        nh_note(p, "charge pump at %.1f V above VM: all transistors off", pump);
        d->reg[STAT2] |= VCP_UV;
    }
    if (high && !d->too_high) {
        nh_note(p, "%.1f V at VM: all transistors off", supply);
        d->reg[IC_STAT] |= OVP;
    }
    if (!BY_SPI && ((d->pump_low && !low) || (d->too_high && !high))) {
        d->stopped = true;
        d->retry_at = nh_now(p) + RETRY;
    }
    d->pump_low = low;
    d->too_high = high;
}

static void ask(nh_part *p, drv *d) {
    uint8_t want[PHASES], high = 0;
    for (int k = 0; k < PHASES; k++) {
        bool h = nh_level(p, INH[k]), l = nh_level(p, INL[k]);
        want[k] = d->three ? (l ? h ? HIGH : LOW : OPEN) : h == l ? OPEN : h ? HIGH : LOW;
        high |= (uint8_t)(h << k);
    }
    d->limited &= (uint8_t) ~(high & ~d->high);
    d->whole &= high;
    d->high = high;
    phases_ask(p, &d->guard, &d->phases, want);
}

/* [8.3.13]: the mean of the three amplifiers against the level at ILIM; the high sides are off until
 * their inputs rise again, or until a beat of the inner clock if an input stays high. */
static nh_time limit(nh_part *p, drv *d) {
    nh_time now = nh_now(p), period = (d->reg[CTRL3] & DUTY_40K ? 25 : 50) * NH_US;
    if (now >= d->beat_at) {
        d->beat_at = (now / period + 1) * period;
        d->limited &= (uint8_t)~d->whole;
        d->whole = d->high;
    }
    double into = 0;
    nh_time blind = 0;
    for (int k = 0; k < PHASES; k++) {
        into -= d->phases.is[k] == LOW ? d->phases.amps[k] : 0;
        if (d->phases.is[k] == HIGH && d->phases.changed[k] > blind)
            blind = d->phases.changed[k];
    }
    double seen = nh_volts(p, PIN_AVDD) / 2 - into * d->gain / 3;
    if (seen < nh_volts(p, REFERENCE) && now >= blind + 5 * NH_US)
        for (int k = 0; k < PHASES; k++)
            if (d->phases.is[k] == HIGH)
                d->limited |= (uint8_t)(1u << k);
    return d->beat_at;
}

static void amplify(nh_part *p, drv *d) {
    double reference = nh_volts(p, REFERENCE);
    for (int k = 0; k < PHASES; k++) {
        double volts = reference / 2 + (d->phases.is[k] == LOW ? d->phases.amps[k] * d->gain : 0);
        volts = volts > reference ? reference : volts;
        volts = d->limits || volts < 0 ? 0 : volts;
        if (fabs(volts - d->shown[k]) < 0.5e-3)
            continue; /* a source that never rests keeps the simulation from taking long steps */
        d->shown[k] = volts;
        nh_tune(p, SENSED[k], volts);
    }
}

static void overcurrent(nh_part *p, drv *d) {
    static const char *const NAMES[2 * PHASES] = {"high A", "low A", "high B", "low B", "high C", "low C"};
    /* STAT1 has the low side of each phase in the lower bit. */
    static const uint8_t BIT[2 * PHASES] = {2, 1, 8, 4, 32, 16};
    unsigned how = BY_SPI ? d->reg[CTRL4] & 3 : RETRIES;
    for (int t = 0; t < 2 * PHASES; t++) {
        if (!(d->phases.over >> t & 1))
            continue;
        if (!(d->reg[STAT1] & BIT[t]))
            nh_note(p, "overcurrent: %.1f A through transistor %s", d->phases.amps[t / 2], NAMES[t]);
        d->reg[STAT1] |= BIT[t];
    }
    if (BY_SPI)
        d->reg[IC_STAT] |= OCP;
    if (how != REPORTS) {
        d->stopped = true;
        d->retry_at = how == LATCHED                        ? NH_NEVER
                      : BY_SPI && d->reg[CTRL4] & OCP_RETRY ? nh_now(p) + 500 * NH_MS
                                                            : nh_now(p) + RETRY;
    }
}

static nh_time work(nh_part *p, drv *d) {
    nh_time now = nh_now(p), next = now + (BY_SPI ? 10 : 20) * NH_US;
#if BY_SPI
    bool off = nh_level(p, PIN_DRVOFF) || d->reg[CTRL4] & DRV_OFF;
    if (d->first_look && now >= d->until + 100 * NH_US) {
        d->first_look = false;
        if (nh_volts(p, PIN_NFAULT) < 2.2 && !(d->reg[IC_STAT] & FAULT))
            nh_fault(p,
                     "nFAULT is at %.1f V after power up, below 2.2 V the chip enters its test mode: "
                     "pull it up to 1.8 V to 5 V, and to more than 2.2 V when power comes",
                     nh_volts(p, PIN_NFAULT));
    }
#else
    bool off = false;
#endif
    if (now >= d->retry_at) {
        d->stopped = false;
        d->retry_at = NH_NEVER;
    }
    watch_supplies(p, d);
    phases_arrive(p, &d->phases);
    next = earlier(next, phases_watch(p, LEGS, &d->guard, &d->phases, PIN_VM));
    if (d->phases.over)
        overcurrent(p, d);
    if (d->limits)
        next = earlier(next, limit(p, d));
    off = off || d->stopped || d->pump_low || d->too_high;
    uint8_t want[PHASES];
    for (int k = 0; k < PHASES; k++) {
        want[k] = off ? OPEN : d->phases.asked[k];
        if (want[k] == HIGH && d->limited >> k & 1)
            want[k] = d->reg[CTRL5] & ILIM_RECIR ? OPEN : LOW;
    }
    next = earlier(next, phases_move(p, LEGS, &d->guard, &d->phases, want));
    amplify(p, d);
    show(p, d);
    return earlier(next, d->retry_at);
}

static nh_time ignores(nh_part *p, drv *d) {
    static const char *const WHY[] = {0, "nSLEEP is low", "DRVOFF is high", "DRV_OFF is set",
                                      "an overcurrent is latched"};
    bool asks = false, pin = false, bit = false;
    for (int k = 0; k < PHASES; k++)
        asks |= nh_level(p, INH[k]);
#if BY_SPI
    pin = nh_level(p, PIN_DRVOFF);
    bit = d->reg[CTRL4] & DRV_OFF;
#endif
    unsigned why = !nh_level(p, PIN_NSLEEP) ? 1 : pin ? 2 : bit ? 3 : d->stopped && d->retry_at == NH_NEVER ? 4 : 0;
    return ignored_ask(p, &d->ignored, asks, why, WHY);
}

static void go_on(nh_part *p, drv *d) {
    nh_time now = nh_now(p), next = NH_NEVER, looks = NH_NEVER;
    if (d->mode != ASLEEP && d->low_at != NH_NEVER && now >= d->low_at + SLEEPS)
        sleep(p, d);
    if (d->mode == ASLEEP && d->low_at == NH_NEVER)
        wake_up(p, d);
    if (d->mode != ASLEEP && d->flying.at != FLYING_DONE) {
        looks = flying_look(p, &d->flying, ELEM_LIFT_VOLTS, PIN_CPL, "CPH and CPL");
        if (d->flying.good)
            nh_tune(p, ELEM_PUMP_VOLTS, BY_SPI ? 4.7 : 5);
    }
    if (d->mode == WAKING && now >= d->until) {
#if !BY_SPI
        d->reg[CTRL5] = level(p, PIN_GAIN);
        d->reg[CTRL2] = (uint8_t)(level(p, PIN_SLEW) << 3 | (level(p, PIN_MODE) >= 2 ? 2 << 1 : 0));
        set_up(d);
#endif
        phases_off(p, LEGS, &d->phases);
        d->mode = READY;
        d->reg[IC_STAT] = 0;
        ask(p, d);
    }
    if (d->mode == WAKING) {
        next = earlier(d->until, now + 10 * NH_US);
    } else if (d->mode == READY) {
        if (nh_volts(p, PIN_AVDD) < AVDD_LOW) {
            nh_note(p, "AVDD at %.1f V: the chip starts anew", nh_volts(p, PIN_AVDD));
            phases_off(p, LEGS, &d->phases);
            wake_up(p, d);
            next = d->until;
        } else {
            next = work(p, d);
        }
    }
#if BY_SPI
    if (d->mode != ASLEEP)
        regulate(p, d);
#endif
    if (d->mode != ASLEEP && d->low_at != NH_NEVER)
        next = earlier(next, d->low_at + SLEEPS);
    nh_wake_at(p, earlier(earlier(next, looks), ignores(p, d)));
}

/* ------------------------------------------------------------------------ SPI, [8.5] */

#if BY_SPI
static void write_register(nh_part *p, drv *d, unsigned address, uint8_t data) {
    if (address < CTRL1 || (address > CTRL6 && address != CTRL10)) {
        nh_fault(p, "write to register %u, which cannot be written", address);
        return;
    }
    if (address == CTRL1) {
        if ((data & 7) == 3)
            d->locked = false;
        if ((data & 7) == 6)
            d->locked = true;
        d->reg[CTRL1] = data & 7;
        return;
    }
    if (d->locked)
        return;
    if (address == CTRL2 && (data ^ d->reg[CTRL2]) & 6 &&
        (d->high || nh_level(p, PIN_INLA) || nh_level(p, PIN_INLB) || nh_level(p, PIN_INLC)))
        nh_fault(p, "PWM_MODE changed while inputs are high: take all INHx and INLx low before");
    if (address == CTRL5 && data & RECTIFIES)
        nh_note(p, "EN_ASR and EN_AAR are not simulated: the diodes carry the current here");
    if (address == CTRL10 && data & 1 << 4)
        nh_note(p, "the delay compensation is not simulated");
    d->reg[address] = data;
    if (address == CTRL2 && data & 1) {
        d->reg[CTRL2] &= (uint8_t)~1;
        clear_faults(d);
    }
    set_up(d);
    ask(p, d);
}

static void select_chip(nh_part *p, drv *d, bool high) {
    uint8_t wrong = 0;
    if (high && d->selected && d->bits != 16) {
        nh_fault(p, "SPI word of %u bits: they are 16 bits long, this one is ignored", d->bits);
        wrong = SPI_SCLK_FLT;
    } else if (high && d->selected) {
        unsigned address = d->in >> 9 & 63;
        if (__builtin_parity(d->in)) {
            nh_fault(p, "SPI word %04x: the number of its ones is odd, bit 8 makes it even", d->in);
            wrong = SPI_PARITY;
        } else if (address > CTRL10) {
            nh_fault(p, "there is no register %u", address);
            wrong = SPI_ADDR_FLT;
        } else if (!(d->in & 0x8000)) {
            write_register(p, d, address, d->in & 0xff);
        }
    }
    if (wrong) {
        d->reg[STAT2] |= wrong;
        d->reg[IC_STAT] |= SPI_FLT;
    }
    d->selected = !high;
    d->bits = 0;
    d->in = 0;
    d->clock_at = 0;
    nh_drive(p, PIN_SDO, NH_Z);
    if (!high && nh_level(p, PIN_SCLK))
        nh_fault(p, "SCLK is high when nSCS falls: the clock rests low (SPI mode 1)");
}

static bool give(drv *d) {
    if (d->bits == 0)
        d->out = (uint16_t)(d->reg[IC_STAT] << 8);
    if (d->bits == 8) {
        unsigned address = d->in >> 1 & 63;
        d->out |= address < REGISTERS ? d->reg[address] : 0;
    }
    return d->bits < 16 && d->out >> (15 - d->bits) & 1;
}

static void take(drv *d, bool bit) {
    if (d->bits < 16)
        d->in = (uint16_t)(d->in << 1 | bit);
    if (d->bits < 255)
        d->bits++;
}

/* Data goes out with the rising edge and is taken in with the falling one. */
static void clock(nh_part *p, drv *d, bool high) {
    if (!d->selected)
        return;
    if (high) {
        if (d->clock_at && nh_now(p) - d->clock_at < 95 * NH_NS)
            nh_fault(p, "SCLK period of %.0f ns, at least 100 ns are needed",
                     (double)(nh_now(p) - d->clock_at) / NH_NS);
        d->clock_at = nh_now(p);
        nh_drive(p, PIN_SDO, give(d) ? NH_HIGH : NH_LOW);
        return;
    }
    take(d, nh_level(p, PIN_SDI));
}

/* The bits of a transfer that comes as a message, one by one. */
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    drv *d = state;
    (void)p, (void)port;
    if (!d->selected)
        return 1;
    if (bits)
        take(d, in);
    return give(d);
}
#endif

static void power(nh_part *p, void *state, bool on) {
    drv *d = state;
    *d = (drv){.low_at = nh_now(p), .retry_at = NH_NEVER, .first_look = true};
    sleep(p, d);
    if (!on)
        return;
    static const int DOWN[] = {PIN_NSLEEP, PIN_INHA, PIN_INLA, PIN_INHB, PIN_INLB, PIN_INHC, PIN_INLC};
    for (unsigned i = 0; i < sizeof DOWN / sizeof *DOWN; i++)
        nh_pull(p, DOWN[i], NH_LOW);
#if BY_SPI
    nh_pull(p, PIN_DRVOFF, NH_LOW);
    nh_pull(p, PIN_SDI, NH_LOW);
    nh_pull(p, PIN_SCLK, NH_LOW);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPHA});
#endif
    if (nh_level(p, PIN_NSLEEP))
        d->low_at = NH_NEVER;
    go_on(p, d);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    drv *d = state;
#if BY_SPI
    if (d->mode == READY && pin == PIN_NSCS)
        select_chip(p, d, high);
    if (d->mode == READY && pin == PIN_SCLK)
        clock(p, d, high);
    if (pin == PIN_SCLK || pin == PIN_SDI || (pin == PIN_NSCS && !high))
        return;
#endif
    if (pin == PIN_NSLEEP && high) {
        nh_time low = d->low_at == NH_NEVER ? 0 : nh_now(p) - d->low_at;
        d->low_at = NH_NEVER;
        if (d->mode == READY && low >= PULSE_LEAST && low <= PULSE_MOST)
            clear_faults(d);
    } else if (pin == PIN_NSLEEP) {
        d->low_at = nh_now(p);
    } else if (d->mode == READY) {
        uint8_t before = d->high;
        ask(p, d);
        /* OCP_CBC: a new cycle clears the fault. */
        if (BY_SPI && d->reg[CTRL4] & OCP_CBC && d->high & ~before && d->stopped && d->reg[IC_STAT] & OCP)
            clear_faults(d);
    }
    go_on(p, d);
}

const nh_model drv831x_model = {
    .name = NAME,
    .state_size = sizeof(drv),
    .power = power,
    .wake = wake,
    .edge = edge,
#if BY_SPI
    .spi = spi,
#endif
};
