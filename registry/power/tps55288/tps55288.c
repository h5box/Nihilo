/* TI TPS55288, after the datasheet SLVSF01B. Once in a period of the converter it decides when each of the four
 * transistors opens and closes; with that it also does everything else, and while nothing switches it looks every 50
 * us.
 *
 * The input side is `1`, on the board; the output side `2`, inside. */
#include "nh_model.h"

#define REGMAP_NEXT 1
#include "model/regmap/regmap.h"

enum { REF_LSB, REF_MSB, IOUT_LIMIT, VOUT_SR, VOUT_FS, CABLE, MODE, STATUS };
enum { LIMIT_EN = 0x80, OUTER = 0x80, CABLE_OUTER = 0x08 };
enum { OE = 0x80, FSWDBL = 0x40, HICCUP = 0x20, DISCHG = 0x10, VCC_OUTER = 0x08, FORCED = 0x02, BY_REGISTER = 0x01 };
enum { SCP = 0x80, OCP = 0x40, OVP = 0x20, FAULTS = 0xe0 };
enum { BOOST, BUCK, BOTH };

#define TICK (50 * NH_US)
#define SOFT_START 4e-3
#define HICCUP_TIME (76 * NH_MS)
#define DEAD 20e-9
#define ON_LEAST 90e-9
#define OFF_LEAST 100e-9
#define GM 190e-6
#define GM_LIMIT 190e-6 /* the same for the current of the output, which goes well with figure 8-12 */
#define COMP_ZERO 0.75
#define COMP_LOW 0.7
#define COMP_HIGH 1.8
#define SENSE_OHMS 0.055 /* section 8.2.2.7: V at COMP for each A in the coil */
#define BURST 1.0        /* A, an estimate */
#define PEAK (25 / 16.5) /* of the limit of the mean current */

/* The loop of the coil's current, an estimate. The smallest coil allowed is 1.2 H over the frequency in Hz, so that 1.2
 * V change its current by 1 A in a period, whatever the frequency. */
#define AMPS_GAIN 0.4
#define AMPS_LAG 20.0 /* periods */

enum { H1, L1, H2, L2, GATES, ZERO };
typedef struct step {
    nh_time at;
    uint8_t gate;
    bool on;
} step;
typedef enum { OFF, STANDBY, READY, RUNS, RESTS } stage;

typedef struct chip {
    regmap map;
    uint8_t stage, region, said;
    bool gate[GATES], low_side, forced, outer_vcc, bursts, over, limits, turn, gives, dith_falls, mode_known;
    uint8_t steps, next;
    step plan[10];
    nh_time began, period, looked, since, limited_since;
    double set, soft;     /* what the reference shall be, and what it is */
    double seen, sum;     /* the coil's current at the last look, and its integral since the period began */
    double lost, asked;   /* V over the resistances; A */
    double most, rise;    /* A; how much the current rises in 1 s for each V over the coil */
    double from, slope_v; /* the current where a part of the period begins that shows `rise`, and the V over the coil */
    nh_time from_at;
    double tuned[24];
} chip;

static double between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}
static double least(double a, double b) {
    return a < b ? a : b;
}
static double most(double a, double b) {
    return a > b ? a : b;
}

static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}
static bool is(nh_part *p, const chip *c, unsigned address, unsigned bits) {
    return get(p, c, address) & bits;
}

/* What was tuned before stays, unless it changes by more than a hundredth of `whole`. */
enum { T_MORE, T_LESS, T_CDC, T_LIFT, T_GATES, T_SELF, T_HELD, T_IN, T_OUT, T_PUMP1, T_PUMP2, T_DISCH, T_HYST, T_UP };
enum { T_DOWN = T_UP + 1, T_TELLS, T_NOTHING, T_ASKS };
static void tune(nh_part *p, chip *c, int slot, int param, double to, double whole) {
    double change = to > c->tuned[slot] ? to - c->tuned[slot] : c->tuned[slot] - to;
    if (change <= 0.01 * whole && !(to == 0 && change > 0))
        return;
    c->tuned[slot] = to;
    nh_tune(p, param, to);
}

static void set_gate(nh_part *p, chip *c, int gate, bool on) {
    if (c->gate[gate] == on)
        return;
    c->gate[gate] = on;
    switch (gate) {
    case H1:
        nh_tune(p, ELEM_H1_DOWN_CLOSED, !on);
        nh_tune(p, ELEM_H1_UP_CLOSED, on);
        return;
    case L1:
        nh_tune(p, ELEM_L1_DOWN_CLOSED, !on);
        nh_tune(p, ELEM_L1_UP_CLOSED, on);
        return;
    case H2:
        nh_tune(p, ELEM_H2_CLOSED, on);
        return;
    default:
        nh_tune(p, ELEM_L2_CLOSED, on);
    }
}

static void add(chip *c, double after, int gate, bool on) {
    nh_time at = c->began + (nh_time)(after * 1e12);
    uint8_t i = c->steps++;
    for (; i > 0 && c->plan[i - 1].at > at; i--)
        c->plan[i] = c->plan[i - 1];
    c->plan[i] = (step){at, (uint8_t)gate, on};
}

static void open_all(nh_part *p, chip *c) {
    for (int i = 0; i < GATES; i++)
        set_gate(p, c, i, false);
}

/* ------------------------------------------------------------------ faults */

static void show(nh_part *p, chip *c) {
    bool low = !is(p, c, VOUT_FS, OUTER) && get(p, c, STATUS) & get(p, c, CABLE) & FAULTS;
    tune(p, c, T_TELLS, ELEM_TELLS_CLOSED, low, 1);
}
static void happens(nh_part *p, chip *c, unsigned fault) {
    if (is(p, c, STATUS, fault))
        return;
    regmap_set(p, &c->map, STATUS, get(p, c, STATUS) | fault);
    show(p, c);
}

/* --------------------------------------------------------------- reference */

static double ratio(nh_part *p, const chip *c) {
    static const double OF[] = {0.2256, 0.1128, 0.0752, 0.0564};
    return OF[get(p, c, VOUT_FS) & 3];
}

/* A pin that is held at `whole` through 10 kohm: what hangs there. */
static double ohms_at(double at, double whole) {
    double part = between(at / whole, 0, 0.99999);
    return 10e3 * part / (1 - part);
}

static double frequency(nh_part *p, chip *c) {
    double ohms = between(ohms_at(nh_volts(p, PIN_FSW), 1), 5e3, 200e3), hertz = 1e9 / (0.05 * ohms + 20);
    double dith = nh_volts(p, PIN_DITH_SYNC);
    if (dith > 0.4 && dith < 1.2)
        hertz *= dith; /* 7 % for 70 mV */
    if (is(p, c, MODE, FSWDBL) && c->region == BOTH)
        hertz *= 2;
    return hertz;
}

/* 2 uA push the capacitor at DITH/SYNC up and down between 0.93 and 1.07 V. */
static void wanders(nh_part *p, chip *c) {
    double at = nh_volts(p, PIN_DITH_SYNC);
    c->dith_falls = c->dith_falls ? at > 0.93 : at >= 1.07;
    bool on = c->stage == RUNS && at < 1.2;
    tune(p, c, T_UP, ELEM_DITH_UP_AMPS, on && !c->dith_falls ? 2e-6 : 0, 2e-6);
    tune(p, c, T_DOWN, ELEM_DITH_DOWN_AMPS, on && c->dith_falls ? 2e-6 : 0, 2e-6);
}

/* Table 7-1, and the mode pin or register 6 say what feeds VCC. */
static void feeds(nh_part *p, chip *c) {
    double in = nh_volts(p, PIN_VIN), out = nh_volts(p, PIN_VOUT), decides = in < out ? in : out;
    c->low_side = decides < (c->low_side ? 6.2 : 5.9); /* the lower one is too low to feed it */
    bool from_in = (in < out) != c->low_side, on = !c->outer_vcc && c->stage != OFF;
    tune(p, c, T_IN, ELEM_RUN_IN_VOLTS, on && from_in ? 2 : 0, 2);
    tune(p, c, T_OUT, ELEM_RUN_OUT_VOLTS, on && !from_in ? 2 : 0, 2);
}

static void modes(nh_part *p, chip *c) {
    if (is(p, c, MODE, BY_REGISTER)) {
        c->forced = is(p, c, MODE, FORCED);
        c->outer_vcc = is(p, c, MODE, VCC_OUTER);
        if (get(p, c, MODE) & 0x04)
            nh_fault(p, "I2CADD makes the address 0x75, and this part is described with 0x74");
        return;
    }
    if (c->mode_known)
        return;
    static const double ABOVE[] = {0.027, 0.097, 0.189, 0.351, 0.614, 0.880, 1.220};
    double at = nh_volts(p, PIN_MODE);
    unsigned n = 0;
    while (n < 7 && at > ABOVE[n])
        n++;
    c->mode_known = true;
    c->forced = !(n & 1);
    c->outer_vcc = n >= 4;
    if (n & 2)
        nh_fault(p, "the resistor at MODE makes the address 0x75, and this part is described with 0x74");
}

/* ------------------------------------------------------------------ stages */

static void enter(nh_part *p, chip *c, stage to) {
    c->stage = to;
    c->since = nh_now(p);
    if (to != RUNS) {
        open_all(p, c);
        c->steps = c->next = 0;
        tune(p, c, T_MORE, ELEM_MORE_AMPS, 0, 60e-6);
        tune(p, c, T_LESS, ELEM_LESS_AMPS, 0, 60e-6);
        tune(p, c, T_PUMP1, ELEM_PUMP1_VOLTS, 0, 5);
        tune(p, c, T_PUMP2, ELEM_PUMP2_VOLTS, 0, 5);
        tune(p, c, T_GATES, ELEM_GATES_AMPS, 0, 1e-3);
        tune(p, c, T_CDC, ELEM_TOLD_VOLTS, 0, 1);
        tune(p, c, T_LIFT, ELEM_LIFTS_AMPS, 0, 1e-6);
        wanders(p, c);
    }
    tune(p, c, T_NOTHING, ELEM_NOTHING_CLOSED, to != RUNS, 1);
    bool awake = to != OFF;
    tune(p, c, T_SELF, ELEM_SELF_AMPS, awake ? 760e-6 : 6.8e-6, 760e-6);
    if (to == RUNS) {
        c->soft = c->lost = c->asked = c->sum = 0;
        c->rise = 0;
        c->limited_since = 0;
        c->bursts = c->limits = false;
        c->region = BUCK;
        c->seen = nh_amps(p, ELEMENT_INNER);
        c->began = c->looked = c->from_at = nh_now(p);
    } else {
        tune(p, c, T_HELD, ELEM_HELD_AMPS, 0, 760e-6);
    }
}

static void idles(nh_part *p, chip *c) {
    double enable = nh_volts(p, PIN_EN_UVLO), vcc = nh_volts(p, PIN_VCC);
    bool on = enable > (c->stage > STANDBY ? 1.216 : 1.23);
    tune(p, c, T_HYST, ELEM_HYSTERESIS_AMPS, on ? 5e-6 : 0, 5e-6);
    if (enable < 0.4 || (c->stage == OFF && enable < 1.15)) {
        if (c->stage != OFF) {
            regmap_reset(p, &c->map, 0);
            c->mode_known = false;
            enter(p, c, OFF);
            show(p, c);
        }
        feeds(p, c);
        tune(p, c, T_ASKS, ELEM_ASKS_AMPS, 0, 10e-6);
        tune(p, c, T_DISCH, ELEM_EMPTIES_AMPS, 0, 0.1);
        return;
    }
    if (c->stage == OFF)
        enter(p, c, STANDBY);
    feeds(p, c);
    tune(p, c, T_ASKS, ELEM_ASKS_AMPS, c->mode_known ? 0 : 10e-6, 10e-6);
    if (c->stage == STANDBY && nh_now(p) - c->since > 3 * TICK && vcc > 2.5) {
        modes(p, c);
        if (on)
            enter(p, c, READY);
    } else if (!on && c->stage > STANDBY) {
        enter(p, c, STANDBY);
    }
    bool wants = is(p, c, MODE, OE);
    bool empties = c->stage == READY && !wants && is(p, c, MODE, DISCHG) && nh_volts(p, PIN_VOUT) > 0.8;
    tune(p, c, T_DISCH, ELEM_EMPTIES_AMPS, empties ? 0.1 : 0, 0.1);
    if (!wants && c->stage > READY)
        enter(p, c, READY);
    else if (c->stage == RESTS && nh_now(p) - c->since >= HICCUP_TIME)
        enter(p, c, RUNS);
    else if (c->stage == READY && wants)
        enter(p, c, RUNS);
}

/* --------------------------------------------------------------- converter */

/* The coil's current runs in straight lines between the looks. */
static void looks(nh_part *p, chip *c) {
    double amps = nh_amps(p, ELEMENT_INNER);
    c->sum += (amps + c->seen) / 2 * (double)(nh_now(p) - c->looked) * 1e-12;
    c->seen = amps;
    c->looked = nh_now(p);
}

/* What stands at COMP asks for the current: the error of the voltage and, when it is too much, that of the output's
 * current move it. */
static void regulates(nh_part *p, chip *c, double t, double out) {
    double comp = nh_volts(p, PIN_COMP), sense = nh_volts(p, PIN_ISP) - nh_volts(p, PIN_ISN), part = ratio(p, c);
    bool outer = is(p, c, VOUT_FS, OUTER);
    static const double SLEW[] = {1.25e3, 2.5e3, 5e3, 10e3};
    static const double DELAY[] = {128e-6, 3.072e-3, 6.144e-3, 12.288e-3};
    double here = (double)(nh_now(p) - c->since) * 1e-12;
    double step = here < SOFT_START ? c->set / SOFT_START * t : SLEW[get(p, c, VOUT_SR) & 3] * part * t;
    c->soft += between(c->set - c->soft, -step, step);

    double at50 = between(sense / 50e-3, 0, 1.3), wanted = c->soft;
    bool by_pin = is(p, c, CABLE, CABLE_OUTER);
    if (!by_pin && !outer)
        wanted += 0.1 * (get(p, c, CABLE) & 7) * at50 * part;
    /* 3 V at 50 mV over the resistor at CDC flow at FB with an outer divider: equation 8. */
    double cdc = between(20 * sense, 0, 1.3);
    tune(p, c, T_CDC, ELEM_TOLD_VOLTS, cdc, 1);
    double at = nh_volts(p, PIN_CDC), ohms = cdc > 1e-3 && at < cdc ? 100 * at / (cdc - at) : 1e9;
    tune(p, c, T_LIFT, ELEM_LIFTS_AMPS, outer && by_pin ? 3 * between(sense, 0, 0.1) / most(ohms, 1e3) : 0, 1e-6);

    double back = outer ? nh_volts(p, PIN_FB_INT) : out * part;
    double amps = between(GM * (wanted - back), -20e-6, 60e-6);
    double limit = 0.5e-3 * (get(p, c, IOUT_LIMIT) & 0x7f);
    /* What has reached the limit for long enough is held there until it takes a good deal less. */
    if (!is(p, c, IOUT_LIMIT, LIMIT_EN) || sense < (c->limits ? 0.7 : 1) * limit - 0.5e-3) {
        c->limited_since = 0;
        c->limits = false;
    } else if (!c->limited_since) {
        c->limited_since = nh_now(p);
    }
    double lasts = c->limited_since ? (double)(nh_now(p) - c->limited_since) * 1e-12 : 0;
    if (lasts >= DELAY[get(p, c, VOUT_SR) >> 4 & 3]) {
        c->limits = true;
        double less = between(GM_LIMIT * (limit - sense), -20e-6, 60e-6);
        if (less <= amps) {
            happens(p, c, OCP);
            amps = less;
        }
    }

    /* 0.6 V at ILIM, and as much of the limit as section 7.3.9 says. */
    double pin = most(ohms_at(nh_volts(p, PIN_ILIM), 0.6), 5e3);
    c->most = between(0.6 * out, 0.25, 1) * 330e3 / pin;
    bool saves = !c->forced && here >= SOFT_START;
    double low = c->bursts ? COMP_ZERO + 0.05 : COMP_LOW,
           high = least(COMP_HIGH, COMP_ZERO + 1.2 * c->most * SENSE_OHMS);
    if ((comp <= low && amps < 0) || (comp >= high && amps > 0))
        amps = 0;
    tune(p, c, T_MORE, ELEM_MORE_AMPS, amps > 0 ? amps : 0, 20e-6);
    tune(p, c, T_LESS, ELEM_LESS_AMPS, amps < 0 ? -amps : 0, 20e-6);

    c->asked = between((comp - COMP_ZERO) / SENSE_OHMS, -1, c->most);
    if (!c->forced || here < SOFT_START)
        c->asked = most(c->asked, 0);
    if (!saves) {
        c->bursts = false;
    } else if (c->bursts) {
        c->bursts = !(back < wanted && c->asked > BURST);
    } else {
        c->bursts = c->asked < BURST && back > wanted;
        c->gives = false;
    }
    if (c->bursts) {
        c->gives = back < (c->gives ? 1.005 : 1) * wanted;
        c->asked = BURST;
    }
    bool shorted = here >= SOFT_START && out < 0.8 && c->asked >= 0.95 * c->most;
    if (shorted) {
        happens(p, c, SCP);
        if (is(p, c, MODE, HICCUP))
            enter(p, c, RESTS);
    }
}

/* Where the current ends at zero, unless it may flow back. */
static void falls(chip *c, double after, double lasts, double amps, double volts, int gate) {
    if (c->rise <= 0 || volts <= 0.05)
        return;
    double zero = amps / (c->rise * volts);
    if (zero < lasts)
        add(c, after + most(zero, 0), gate, false);
}

static void converts(nh_part *p, chip *c) {
    double t = 1 / frequency(p, c), lasted = (double)(nh_now(p) - c->began) * 1e-12;
    double mean = lasted > 0 ? c->sum / lasted : c->seen;
    double in = most(nh_volts(p, PIN_VIN), 0.5), out = nh_volts(p, PIN_VOUT);
    c->sum = 0;
    c->began = nh_now(p);
    c->steps = c->next = 0;
    regulates(p, c, t, out);
    if (c->stage != RUNS)
        return;
    c->period = c->began + (nh_time)(t * 1e12);
    feeds(p, c);
    wanders(p, c);
    modes(p, c);

    if (out > (c->over ? 22.5 : 23.5)) {
        c->over = true;
        happens(p, c, OVP);
        set_gate(p, c, H1, false);
        set_gate(p, c, H2, false);
        add(c, DEAD, L1, true);
        add(c, DEAD, L2, true);
        return;
    }
    if (c->over) {
        c->over = false;
        set_gate(p, c, L1, false);
        set_gate(p, c, L2, false);
    }
    bool rectifies = !c->forced || nh_now(p) - c->since < 4 * NH_MS;
    if ((c->bursts && !c->gives) || (rectifies && c->asked <= 0)) {
        /* It waits, once the coil is empty. */
        if (c->seen < 0.05)
            open_all(p, c);
        c->lost = 0;
        return;
    }

    double wrong = c->asked - mean;
    c->lost = between(c->lost + AMPS_GAIN * wrong / AMPS_LAG, -out, 3);
    double over = between(AMPS_GAIN * wrong, -0.5 * in, 0.5 * in) + c->lost, needs = most(out + over, 0);
    double r = needs / in, room = (c->most * PEAK - c->seen);
    bool second; /* the output side switches, and not the input side */
    double x;    /* the share of the period in which that gives the coil more current */
    if (r <= 0.88) {
        c->region = BUCK;
        second = false;
        x = r;
    } else if (r >= 1.12) {
        c->region = BOOST;
        second = true;
        x = 1 - (in - over) / most(out, 0.1);
    } else {
        /* Two periods together: one side takes 12 %, the other what is missing. */
        c->region = BOTH;
        second = c->turn = !c->turn;
        double a = 0.12, b = 0.12;
        if (r <= 1)
            a = 2 - ((2 - b) * out + 2 * over) / in;
        else
            b = 2 - ((2 - a) * in - 2 * over) / most(out, 0.1);
        x = second ? between(b, 0.02, 0.5) : 1 - between(a, 0.02, 0.5);
    }
    regmap_set(p, &c->map, STATUS, (get(p, c, STATUS) & FAULTS) | c->region);

    double volts = second ? in : in - out;
    if (c->rise > 0 && volts > 0.1)
        x = least(x, most(room, 0) / (c->rise * volts * t));
    if (second) {
        double on = x * t;
        add(c, 0, L1, false);
        add(c, DEAD, H1, true);
        if (on < 40e-9) {
            add(c, 0, L2, false);
            add(c, DEAD, H2, true);
        } else {
            on = between(on, 0, t - OFF_LEAST - 2 * DEAD);
            add(c, 0, H2, false);
            add(c, DEAD, L2, true);
            add(c, DEAD + on, L2, false);
            add(c, 2 * DEAD + on, H2, true);
            if (rectifies && c->rise > 0)
                falls(c, 2 * DEAD + on, t - 2 * DEAD - on, c->seen + c->rise * in * on, out - in, H2);
        }
    } else {
        double on = x * t;
        add(c, 0, L2, false);
        add(c, DEAD, H2, true);
        if (on >= t - 2 * DEAD) {
            add(c, 0, L1, false);
            add(c, DEAD, H1, true);
        } else if (on >= ON_LEAST / 2) {
            on = most(on, ON_LEAST);
            add(c, 0, L1, false);
            add(c, DEAD, H1, true);
            add(c, DEAD + on, H1, false);
            add(c, 2 * DEAD + on, L1, true);
            if (rectifies && c->rise > 0)
                falls(c, 2 * DEAD + on, t - 2 * DEAD - on, c->seen + c->rise * (in - out) * on, out, L1);
        } else {
            add(c, 0, H1, false);
            if (!rectifies || c->seen > 0.1)
                add(c, DEAD, L1, true);
            else
                add(c, 0, L1, false);
        }
    }
    double tops = nh_volts(p, PIN_VCC);
    tune(p, c, T_PUMP1, ELEM_PUMP1_VOLTS, c->region == BOOST ? tops : 0, 10);
    tune(p, c, T_PUMP2, ELEM_PUMP2_VOLTS, c->region == BUCK ? tops : 0, 10);
    tune(p, c, T_GATES, ELEM_GATES_AMPS, second ? 20e-9 / t : 0, 10e-3);
}

/* Between the edges of the side that switches, the coil's current shows how large the coil is. */
static void learns(nh_part *p, chip *c, const step *s) {
    bool begins = s->on && (s->gate == L2 || (s->gate == H1 && !c->gate[H1]));
    bool ends = !s->on && ((s->gate == L2 && c->gate[L2]) || (s->gate == H1 && c->gate[H1]));
    if (begins) {
        c->from = c->seen;
        c->from_at = nh_now(p);
        c->slope_v = nh_volts(p, PIN_VIN) - (s->gate == L2 ? 0 : nh_volts(p, PIN_VOUT));
    } else if (ends && c->slope_v > 0.5 && c->from_at >= c->began) {
        double lasted = (double)(nh_now(p) - c->from_at) * 1e-12;
        double rise = lasted > 0 ? (c->seen - c->from) / lasted / c->slope_v : 0;
        if (rise > 2e4 && rise < 3e6)
            c->rise = c->rise > 0 ? c->rise + 0.2 * (rise - c->rise) : rise;
    }
}

static void next(nh_part *p, chip *c) {
    nh_time at = c->next < c->steps ? c->plan[c->next].at : c->period;
    nh_wake_at(p, at > nh_now(p) ? at : nh_now(p) + 1);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    if (c->stage != RUNS) {
        idles(p, c);
        if (c->stage != RUNS) {
            nh_wake_at(p, nh_now(p) + TICK);
            return;
        }
        c->period = nh_now(p);
    }
    looks(p, c);
    while (c->next < c->steps && c->plan[c->next].at <= nh_now(p)) {
        const step *s = &c->plan[c->next++];
        learns(p, c, s);
        set_gate(p, c, s->gate, s->on);
    }
    if (c->next >= c->steps && nh_now(p) >= c->period) {
        if (nh_volts(p, PIN_EN_UVLO) < 1.216 || !is(p, c, MODE, OE)) {
            idles(p, c);
        } else {
            converts(p, c);
        }
        if (c->stage != RUNS) {
            nh_wake_at(p, nh_now(p) + TICK);
            return;
        }
        wake(p, state);
        return;
    }
    next(p, c);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    regmap_reset(p, &c->map, 0);
    c->set = 0.282;
    enter(p, c, OFF);
    nh_wake_at(p, nh_now(p) + TICK);
}

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}
static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == STATUS && value & FAULTS)
        show(p, c);
}
static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == REF_MSB)
        c->set = 45e-3 + 1.129e-3 * (double)((value & 3) << 8 | get(p, c, REF_LSB));
    else if (address == VOUT_FS || address == CABLE)
        show(p, c);
    else if (address == MODE)
        modes(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    (void)port;
    chip *c = state;
    return c->stage >= READY && regmap_start(p, state, &c->map, read);
}
static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    (void)port;
    chip *c = state;
    return (c->map.addressed || byte <= STATUS) && regmap_write(p, state, &c->map, byte);
}
static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return regmap_next(p, state, &((chip *)state)->map);
}
static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    regmap_stop(p, state, &((chip *)state)->map);
}

const nh_model tps55288 = {
    .name = "tps55288",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
