/* TI BQ25756, after the datasheet SLUSEN5. Two halves: once in a period of the converter it decides when each of the
 * four transistors on the board opens and closes, and some thousand times a second it looks at everything else: the
 * input, the battery, its warmth, and what the registers say of them. */
#include "nh_model.h"

#define REGMAP_LITTLE 1
#define REGMAP_NEXT 1
#include "model/regmap/regmap.h"

#define TICK (200 * NH_US)
#define SECONDS 200e-6 /* the same */
#define TICKS(ms) ((ms) * 5)

/* The registers and their bits, pages 41 to 61. */
enum { VFB_REG = 0x00, ICHG_REG = 0x02, IAC_DPM = 0x06, VAC_DPM = 0x08, IAC_REV = 0x0a, VAC_REV = 0x0c };
enum { IPRECHG = 0x10, ITERM = 0x12, STAGES = 0x14, EN_TERM = 0x08, EN_PRECHG = 0x01 };
enum { TIMERS = 0x15, EN_CHG_TMR = 0x08, EN_TMR2X = 0x01, CV_TMR = 0x16 };
enum { CONTROL = 0x17, WD_RST = 0x20, DIS_CE = 0x10, EN_CHG_AFTER = 0x08, EN_HIZ = 0x04, BAT_LOAD = 0x02 };
enum { EN_CHG = 0x01 };
enum { PINS = 0x18, EN_ICHG_PIN = 0x80, EN_ILIM_PIN = 0x40, DIS_PG = 0x20, DIS_STAT = 0x10 };
enum { FORCE_CE = 0x08, FORCE_PG = 0x04, FORCE_STAT2 = 0x02, FORCE_STAT1 = 0x01 };
enum { PATH = 0x19, REG_RST = 0x80, IAC_LOAD = 0x40, EN_PFM = 0x20, EN_REV = 0x01 };
enum { MPPT = 0x1a, FORCE_SWEEP = 0x80, EN_MPPT = 0x01 };
enum { TS_LIMITS = 0x1b, REGION = 0x1c, ISETH = 0x10, EN_JEITA = 0x02, EN_TS = 0x01, TS_REV = 0x1d, BCOLD = 0x20 };
enum { REV_UV = 0x1e, SYSREV_UV = 0x20 };
enum { STATUS1 = 0x21, ADC_DONE = 0x80, IAC_STAT = 0x40, VAC_STAT = 0x20, WD_STAT = 0x08, CHARGE_STAT = 0x07 };
enum { STATUS2 = 0x22, PG_STAT = 0x80, TS_STAT = 0x70 };
enum { STATUS3 = 0x23, CV_EXPIRED = 0x08, REVERSE_STAT = 0x04 };
enum { FAULTS = 0x24, VAC_UV = 0x80, VAC_OV = 0x40, BAT_OCP = 0x20, BAT_OV = 0x10, TSHUT = 0x08, EXPIRED = 0x04 };
enum { DRV_OKZ = 0x02 };
enum { FLAG1 = 0x25, CHARGE_FLAG = 0x01, CV_FLAG = 0x02, FLAG2 = 0x26, TS_FLAG = 0x10, REVERSE_FLAG = 0x08 };
enum { FAULT_FLAG = 0x27, MASK1 = 0x28, MASK2 = 0x29, FAULT_MASK = 0x2a };
enum { ADC = 0x2b, ADC_EN = 0x80, ONE_SHOT = 0x40, CHANNELS = 0x2c, IAC_ADC = 0x2d, IBAT_ADC = 0x2f, VAC_ADC = 0x31 };
enum { VBAT_ADC = 0x33, TS_ADC = 0x37, VFB_ADC = 0x39, DEAD_TIME = 0x3c, DISCHARGE = 0x62, FAST_LOOP = 0x02 };
/* CHARGE_STAT and TS_STAT. */
enum { NOT_CHARGING, TRICKLE, PRE, FAST, TAPER, TOP_OFF = 6, DONE };
enum { TS_NORMAL, TS_WARM, TS_COOL, TS_COLD, TS_HOT };

#define SENSE_OHMS 5e-3 /* of the battery; at the input the registers count in volts across the resistor */
#define VREF_PIN 2.0    /* ICHG and ILIM_HIZ at the limit */
#define ICHG_GAIN 40e-6 /* A out of ICHG for each A of the battery: 2 V at 50 A kohm */
#define ILIM_GAIN 20e-3 /* A out of ILIM_HIZ for each V between ACP and ACN: 2 V at 50 A kohm and 2 mohm */
#define SHORT_OHMS 200.0
#define THETA 29.4
#define TRICKLE_AMPS 0.25 /* an estimate: the document shows IBAT_SHORT without a number */
#define REV_OVER 1.1      /* an estimate */
#define RAMP 1e4          /* V/s at the output, an estimate */
#define RISE 4e3          /* A/s, an estimate */
#define COIL_MOST 30.0    /* an estimate: what stops it is the current of the battery */
#define OCP_AMPS (145e-3 / SENSE_OHMS)

/* The gates, in the order in which the table below has them. */
enum { H1, L1, H2, L2, GATES };
enum { IN, BAT };

typedef struct step {
    nh_time at;
    uint8_t gate;
    bool on;
} step;

typedef enum stage { STOPPED, RESTS, LEARNS, RUNS } stage;
typedef enum { NONE, BY_CURRENT, BY_VOLTS, BY_INPUT_AMPS, BY_INPUT_VOLTS } reason;

typedef struct chip {
    regmap map;
    bool alive, good, wants_good, hiz, backs, host, hot, over, done, failed, cv_expired, regn_in, regn_bat, low;
    bool warm_said;
    uint8_t ts, charge, said_status1, said_status2, said_status3, said_faults;
    uint32_t good_ticks, ts_ticks, end_ticks, again_ticks, ocp_ticks, start_ticks, topoff_ticks, rev_ticks;
    uint32_t ts_wants;
    uint32_t adc_ticks, adc_channel;
    double watchdog, timer, cv_time, topoff;
    double icharge, iinput, self, rest;
    nh_time tick, silent;

    /* Set by the slow half for the other one. */
    double amps_most, volts, input_most, input_least;

    /* The converter. */
    stage stage;
    reason by;
    bool gate[GATES];
    step plan[12];
    uint8_t steps, next_step;
    nh_time began, period;
    double seconds; /* a period */
    double share[2];
    double coil, seen, lost, applied, valley;
    double wanted[5]; /* A that each of the loops has gathered */
    double most;      /* grows after the start */
    double ramp;      /* part of the voltage to be held, after the start */
    double due;       /* A s that have been asked for and not given yet */
    double henries, learned, idle;
    uint32_t pulses, looks, pause;
    bool dcm, alternate;
    double sense[2], sums[2]; /* V across the resistors at the last edge, and V s since the period began */
    nh_time sensed;
} chip;

static unsigned get(nh_part *p, const chip *c, unsigned address) {
    return (unsigned)regmap_get(p, &c->map, address);
}
static bool is(nh_part *p, const chip *c, unsigned address, unsigned bits) {
    return get(p, c, address) & bits;
}
static void change(nh_part *p, chip *c, unsigned address, unsigned bits, unsigned to) {
    regmap_set(p, &c->map, address, (get(p, c, address) & ~bits) | (to & bits));
}
static double between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}
static double least(double a, double b) {
    return a < b ? a : b;
}
static double most(double a, double b) {
    return a > b ? a : b;
}
static double root(double x) {
    double r = x > 1 ? x : 1;
    for (int i = 0; i < 60; i++)
        r = 0.5 * (r + x / r);
    return x > 0 ? r : 0;
}

/* Small changes wait, for each costs a new solution of the circuit. */
static void tune(nh_part *p, int param, double *was, double to, double calm) {
    double by = to > *was ? to - *was : *was - to;
    if (by == 0 || (by < calm * *was && to != 0))
        return;
    *was = to;
    nh_tune(p, param, to);
}

/* The battery side feeds through SRP and SRN alike. */
static void rests(nh_part *p, chip *c, double amps) {
    double was = c->rest;
    tune(p, ELEM_REST_AMPS, &c->rest, amps / 2, 0);
    tune(p, ELEM_REST2_AMPS, &was, amps / 2, 0);
}

/* Of a set of registers: 50 mA in bits 2 and up, across 5 mohm. */
static double amps_of(nh_part *p, const chip *c, unsigned address, unsigned low, unsigned high) {
    unsigned n = get(p, c, address) >> 2;
    return 0.05 * (n < low ? low : n > high ? high : n);
}
static double volts_of(nh_part *p, const chip *c, unsigned address, unsigned low) {
    unsigned n = get(p, c, address) >> 2;
    return 0.02 * (n < low ? low : n > 0xcb2 ? 0xcb2 : n);
}

/* ----------------------------------------------------------------- converter */

static void set_gate(nh_part *p, chip *c, int gate, bool on) {
    static const int UP[] = {ELEM_H1_UP_CLOSED, ELEM_L1_UP_CLOSED, ELEM_H2_UP_CLOSED, ELEM_L2_UP_CLOSED};
    static const int DOWN[] = {ELEM_H1_DOWN_CLOSED, ELEM_L1_DOWN_CLOSED, ELEM_H2_DOWN_CLOSED, ELEM_L2_DOWN_CLOSED};
    if (c->gate[gate] == on)
        return;
    c->gate[gate] = on;
    nh_tune(p, on ? DOWN[gate] : UP[gate], 0);
    nh_tune(p, on ? UP[gate] : DOWN[gate], 1);
}

static void stop(nh_part *p, chip *c, stage to) {
    for (int i = 0; i < GATES; i++)
        set_gate(p, c, i, false);
    c->stage = to;
    c->by = NONE;
    c->steps = c->next_step = 0;
    c->period = NH_NEVER;
    c->start_ticks = 0;
}

static void add(chip *c, double after, int gate, bool on) {
    nh_time at = c->began + (nh_time)(after * 1e12);
    uint8_t i = c->steps++;
    for (; i > 0 && c->plan[i - 1].at > at; i--)
        c->plan[i] = c->plan[i - 1];
    c->plan[i] = (step){at, (uint8_t)gate, on};
}

static double dead(nh_part *p, const chip *c, int side) {
    return 45e-9 + 30e-9 * (get(p, c, DEAD_TIME) >> (side == BAT ? 2 : 0) & 3);
}

/* Section 8.3.3.4: 100 kHz and 20 GHz ohm over the resistor. */
static double period_of(nh_part *p) {
    double at = nh_volts(p, PIN_FSW_SYNC), ohms = at < 0.999 ? 10e3 * at / (1 - at) : 1e7;
    return 1 / between(1e5 + 2e10 / most(ohms, 1), 150e3, 750e3);
}

static bool boot_low(nh_part *p, int side) {
    return side == IN ? nh_volts(p, PIN_BTST1) - nh_volts(p, PIN_SW1) < 3.1
                      : nh_volts(p, PIN_BTST2) - nh_volts(p, PIN_SW2) < 3.1;
}

/* One pulse from a coil without current: both ends of it at first between the source and ground, or, where the source
 * is well above the other side, between the two; then it empties itself into that side. */
static void pulse(nh_part *p, chip *c, int from, double on, bool across, double empties, bool sync) {
    int to = !from, high_from = from == IN ? H1 : H2, low_from = high_from + 1;
    int high_to = to == IN ? H1 : H2, low_to = high_to + 1;
    double gap = dead(p, c, from), start = gap;
    if (c->gate[low_from])
        add(c, 0, low_from, false);
    if (c->gate[high_to])
        add(c, 0, high_to, false);
    if (c->gate[low_to] && (across || on <= 0))
        add(c, 0, low_to, false);
    if (boot_low(p, from) && !c->gate[low_from] && c->valley <= 0) {
        add(c, 0, low_from, true);
        add(c, 200e-9, low_from, false);
        start += 200e-9;
    }
    if (across && boot_low(p, to)) {
        add(c, 0, low_to, true);
        add(c, 200e-9, low_to, false);
        start = 200e-9 + gap;
    }
    if (on > 0) {
        add(c, start, high_from, true);
        add(c, start + on, high_from, false);
        if (across) {
            add(c, start, high_to, true);
        } else {
            add(c, start, low_to, true);
            add(c, start + on, low_to, false);
        }
    }
    if (sync && empties > 3 * gap) {
        double end = start + on + empties - gap;
        add(c, start + on + gap, low_from, true);
        add(c, end, low_from, false);
        if (!across)
            add(c, start + on + gap, high_to, true);
        add(c, end, high_to, false);
    } else if (across && on > 0) {
        add(c, start + on + gap, high_to, false);
    }
}

/* Both sides switch or stand as their shares say: `from` is high at first, `to` low. */
static void switched(nh_part *p, chip *c, int from, double share_from, double share_to) {
    int to = !from, high_from = from == IN ? H1 : H2, high_to = to == IN ? H1 : H2;
    double gap = dead(p, c, from), gap_to = dead(p, c, to), t = c->seconds;
    if (share_from >= 1) {
        if (!c->gate[high_from]) {
            add(c, 0, high_from + 1, false);
            add(c, gap, high_from, true);
        }
    } else if (share_from <= 0) {
        if (!c->gate[high_from + 1]) {
            add(c, 0, high_from, false);
            add(c, gap, high_from + 1, true);
        }
    } else {
        add(c, 0, high_from + 1, false);
        add(c, gap, high_from, true);
        add(c, gap + share_from * t, high_from, false);
        add(c, 2 * gap + share_from * t, high_from + 1, true);
    }
    if (share_to >= 1) {
        if (!c->gate[high_to]) {
            add(c, 0, high_to + 1, false);
            add(c, gap_to, high_to, true);
        }
    } else {
        add(c, 0, high_to, false);
        add(c, gap_to, high_to + 1, true);
        add(c, gap_to + (1 - share_to) * t, high_to + 1, false);
        add(c, 2 * gap_to + (1 - share_to) * t, high_to, true);
    }
}

/* What each of the limits would have the coil take. The lowest one decides; page 69 has the numbers of the loop that
 * holds a voltage: 1/5 to 1/40 of it, gm1, R1, C1. Equation 37 has 50 mV for each
 * ampere and half of the load's resistance, so for a load that takes a current it is 25 mV. */
static double loops(nh_part *p, chip *c, double from, double to, double battery, double input) {
    static const double DIVIDES[] = {1 / 5.0, 1 / 10.0, 1 / 20.0, 1 / 40.0}, FARADS = 75e-12;
    static const double GM[2][4] = {{0.4e-6, 0.47e-6, 0.67e-6, 2e-6}, {2e-6, 2e-6, 2e-6, 2e-6}};
    static const double R[2][4] = {{0.6e6, 1e6, 2.8e6, 2.8e6}, {1.3e6, 1.8e6, 2.8e6, 2.8e6}};
    int row = to <= 8 ? 0 : to <= 16 ? 1 : to <= 32 ? 2 : 3;
    bool fast = c->backs && is(p, c, DISCHARGE, FAST_LOOP);
    double gain = DIVIDES[row] * GM[fast][row] * R[fast][row] / 25e-3, lag = R[fast][row] * FARADS;
    double ratio = to > 0.5 ? most(1, to / from) : 1; /* of the coil's current to the one given */
    double feeds = to < from && from > 0 ? to / from : 1;
    double part[5], room[5], lags[5];
    for (int i = 0; i < 5; i++) {
        part[i] = room[i] = 1e9;
        lags[i] = 60e-6;
    }
    double now = c->backs ? nh_volts(p, PIN_VAC) : nh_volts(p, PIN_FB), wants = c->ramp * c->volts;
    c->ramp = least(1, c->ramp + RAMP * c->seconds / most(to * c->volts / most(now, 0.1), 1));
    room[BY_VOLTS] = 0;
    lags[BY_VOLTS] = lag;
    double takes = c->input_most - input, gets = c->amps_most - battery;
    if (c->backs) {
        part[BY_VOLTS] = gain * (wants - now);
        takes = c->input_most + input;
        gets = c->amps_most + battery;
        room[BY_INPUT_AMPS] = ratio * takes / SENSE_OHMS;
        room[BY_CURRENT] = gets / most(feeds, 0.05);
    } else {
        double at = nh_volts(p, PIN_SRN), in = nh_volts(p, PIN_VAC);
        part[BY_VOLTS] = gain * (wants - now) / c->volts * most(at, 1);
        room[BY_CURRENT] = ratio * gets;
        room[BY_INPUT_AMPS] = takes / SENSE_OHMS / most(feeds, 0.05);
        double spare = least(in - c->input_least, (nh_volts(p, PIN_ACUV) / 1.21 - 1) * in);
        part[BY_INPUT_VOLTS] = 4 * most(spare, -10);
        room[BY_INPUT_VOLTS] = 0;
        lags[BY_INPUT_VOLTS] = 200e-6;
    }
    part[BY_CURRENT] = 0.3 * room[BY_CURRENT];
    part[BY_INPUT_AMPS] = 0.3 * room[BY_INPUT_AMPS];
    c->by = BY_CURRENT;
    double asked = 1e9;
    for (int i = BY_CURRENT; i <= BY_INPUT_VOLTS; i++) {
        c->wanted[i] += part[i] * c->seconds / lags[i];
        if (c->wanted[i] + part[i] < asked) {
            asked = c->wanted[i] + part[i];
            c->by = (reason)i;
        }
    }
    c->most = least(c->most + RISE * c->seconds, COIL_MOST);
    asked = between(asked, 0, c->most);
    /* Those that do not decide stay as near as they can take over from. */
    for (int i = BY_CURRENT; i <= BY_INPUT_VOLTS; i++)
        c->wanted[i] = between(c->wanted[i], -most(part[i], 0), asked + most(room[i] - part[i], 0));
    return asked;
}

/* The coil is not measured: its current follows from the volts at its ends, and slowly from what the battery gets. */
static void observe(chip *c, double battery) {
    double t = c->seconds, share = most(c->share[BAT], 0.05), flows = c->backs ? -battery : battery;
    c->coil += t / c->henries * (c->applied - c->lost);
    c->seen += (c->coil * share - c->seen) * t / (t + 15e-6);
    double missing = between((flows - c->seen) * share / (share * share + 0.05), -5, 5);
    c->coil += 0.1 * missing;
    c->lost = between(c->lost - 0.005 * missing * c->henries / t, -1, 3);
}

/* Both currents come in pulses, and only their mean over a period says something. */
static void sense(nh_part *p, chip *c) {
    nh_time now = nh_now(p);
    double v[2] = {nh_volts(p, PIN_ACP) - nh_volts(p, PIN_ACN), nh_volts(p, PIN_SRP) - nh_volts(p, PIN_SRN)};
    for (int i = 0; i < 2; i++) {
        c->sums[i] += (v[i] + c->sense[i]) / 2 * (double)(now - c->sensed) * 1e-12;
        c->sense[i] = v[i];
    }
    c->sensed = now;
}

static void learn(nh_part *p, chip *c, int from, double source, double sink, double battery) {
    double on = least(24e-6 / most(source, 1), c->seconds / 4), bat = c->backs ? -battery : battery;
    bool full = c->backs ? nh_volts(p, PIN_VAC) > c->volts / 2 : nh_volts(p, PIN_FB) > c->volts;
    unsigned periods = (unsigned)(2e-3 / c->seconds);
    c->looks++;
    c->pause -= c->pause > 0;
    /* What flows without a pulse: the chip itself. */
    if (c->looks > 2 && c->looks <= 18)
        c->idle += bat / 16;
    bool fires = !full && c->looks > 18 && !c->pause;
    if (c->looks > periods / 2) {
        c->learned += (bat - c->idle) * c->seconds;
        c->pulses += fires;
    }
    if (c->looks >= periods) {
        double charge = c->pulses ? c->learned / c->pulses : 0, volts = source * on;
        double henries = c->backs ? volts * on / 2 : volts * volts / (2 * (most(sink, 0) + 1.4));
        c->henries = charge > 1e-9 ? between(henries / charge, 1.5e-6, 30e-6) : 10e-6;
        c->stage = RUNS;
        c->dcm = true;
        c->valley = c->due = c->most = c->lost = c->applied = c->coil = c->seen = 0;
        c->share[IN] = c->share[BAT] = 0;
        for (int i = 0; i < 5; i++)
            c->wanted[i] = 0;
        c->ramp = least(1, (c->backs ? nh_volts(p, PIN_VAC) : nh_volts(p, PIN_FB)) / c->volts);
    } else if (fires) {
        /* The next one when the coil is empty again. */
        c->pause = (uint32_t)(source * on / (most(sink, 0) + 0.7) / c->seconds) + 1;
        pulse(p, c, from, on, false, 0, false);
    }
}

static void convert(nh_part *p, chip *c) {
    int from = c->backs ? BAT : IN, to = !from;
    double source = nh_volts(p, c->backs ? PIN_SRP : PIN_ACN), sink = nh_volts(p, c->backs ? PIN_ACN : PIN_SRP);
    sense(p, c);
    double lasted = (double)(nh_now(p) - c->began) * 1e-12;
    double battery = lasted > 0 ? c->sums[BAT] / lasted / SENSE_OHMS : 0, input = lasted > 0 ? c->sums[IN] / lasted : 0;
    c->sums[IN] = c->sums[BAT] = 0;
    c->began = nh_now(p);
    c->seconds = period_of(p);
    c->period = c->began + (nh_time)(c->seconds * 1e12);
    c->steps = c->next_step = 0;
    if (c->stage == LEARNS) {
        learn(p, c, from, source, sink, battery);
        return;
    }
    bool over = c->backs ? nh_volts(p, PIN_VAC) > REV_OVER * c->volts
                         : nh_volts(p, PIN_FB) > (c->over ? 1.02 : 1.04) * c->volts;
    c->over = over;
    if ((c->backs ? -battery : battery) > OCP_AMPS) {
        nh_note(p, "more than 145 mV between SRP and SRN: a second without the converter");
        c->ocp_ticks = TICKS(1000);
        stop(p, c, RESTS);
        return;
    }
    double t = c->seconds, sink_at = most(sink, 0.5), source_at = most(source, 1);
    if (!c->dcm)
        observe(c, battery);
    double asked = 0;
    if (over)
        for (int i = 0; i < 5; i++)
            c->wanted[i] = 0;
    else
        asked = loops(p, c, source_at, sink_at, battery, input);
    double ratio = sink_at / source_at;
    double ripple = (ratio < 1 ? sink_at * (1 - ratio) : source_at * (1 - 1 / ratio)) * t / c->henries;
    ripple = most(ripple, 0.1 * source_at * t / c->henries);

    if (c->dcm && asked > 0.5 * ripple) {
        c->dcm = false;
        c->coil = 0.5 * ripple;
        c->seen = c->coil * least(1, 1 / ratio);
        c->lost = 0;
        c->due = 0;
    } else if (!c->dcm && asked < 0.45 * ripple && c->coil < 0.6 * ripple) {
        c->dcm = true;
        c->valley = most(0, c->coil - 0.5 * ripple);
        c->due = 0;
    }

    if (c->dcm) {
        bool across = ratio < 0.9;
        double gives = least(1, 1 / ratio), whole = 0.5 * ripple * gives * t;
        c->due = least(c->due + asked * gives * t, whole);
        double enough = is(p, c, PATH, EN_PFM) ? 0.5 * whole : 0.02 * whole, on = 0, empties = 0;
        if (c->due >= enough && c->due > 0 && c->valley <= 0) {
            if (across) {
                double slope = (source_at - sink_at) / c->henries;
                on = root(2 * c->due * sink_at / (slope * source_at));
                empties = slope * on * c->henries / sink_at;
            } else {
                on = root(2 * c->due * c->henries * sink_at) / source_at;
                empties = source_at * on / sink_at;
            }
            c->due = 0;
        }
        empties += c->henries * c->valley / sink_at;
        double fits = 0.9 * t - on;
        if (empties > fits) {
            c->valley = (empties - fits) * sink_at / c->henries;
            empties = fits;
        } else {
            c->valley = 0;
        }
        pulse(p, c, from, on, across, empties, true);
        return;
    }

    /* The mean of the volts at both ends that brings the coil most of the way there in this period. */
    double volts = c->lost + 0.8 * c->henries / t * (asked - c->coil);
    double wants = between((sink + volts) / source_at, 0, 20), high = 1, low = 1;
    if (wants <= 0.9) {
        high = wants;
    } else if (wants >= 1 / 0.9) {
        low = 1 / wants;
    } else {
        /* One period with this side, one with the other, page 23. */
        double b = 0.2 * (wants - 0.9) / (1 / 0.9 - 0.9), a = 2 - wants * (2 - b);
        c->alternate = !c->alternate;
        if (c->alternate)
            high = 1 - a;
        else
            low = 1 - b;
    }
    /* What is too short to be a pulse is none, page 22: 225 ns for the transistor towards the sink. */
    if (boot_low(p, from))
        high = least(high, 1 - 250e-9 / t);
    if (boot_low(p, to))
        low = least(low, 1 - 250e-9 / t);
    high = high * t < 100e-9 ? 0 : high < 1 ? least(high, 1 - 200e-9 / t) : 1;
    low = low < 1 ? between(low, 225e-9 / t, 1 - 100e-9 / t) : 1;
    c->share[from] = high;
    c->share[to] = low;
    c->applied = source * high - sink * low;
    switched(p, c, from, high, low);
}

/* ------------------------------------------------------------- the slow half */

static void interrupt(nh_part *p, chip *c) {
    nh_drive(p, PIN_INT, NH_LOW);
    c->silent = nh_now(p) + 256 * NH_US;
}

/* Bits that have come up, or that have changed: a flag each, and an interrupt if its mask lets it through. */
static void flag(nh_part *p, chip *c, unsigned flags, unsigned mask, unsigned bits) {
    if (!bits)
        return;
    change(p, c, flags, bits, bits);
    if (bits & ~get(p, c, mask))
        interrupt(p, c);
}

/* Table 8-3 and pages 28, 47 and 48. */
static unsigned warmth(nh_part *p, const chip *c, double regn) {
    static const double T5[] = {0.412, 0.377, 0.34375, 0.3125}, T3[] = {0.484, 0.448, 0.412, 0.377};
    static const double T2[] = {0.711, 0.684, 0.655, 0.624}, T1[] = {0.7715, 0.7532, 0.7325, 0.711};
    static const double BHOT[] = {0.377, 0.342, 0.3125, 0};
    if (!is(p, c, REGION, EN_TS) || regn < 3)
        return TS_NORMAL;
    double ts = nh_volts(p, PIN_TS) / regn;
    if (c->backs) {
        double cold = is(p, c, TS_REV, BCOLD) ? 0.8 : 0.7715;
        return ts > cold - (c->ts == TS_COLD ? 0.013 : 0)                           ? TS_COLD
               : ts < BHOT[get(p, c, TS_REV) >> 6] + (c->ts == TS_HOT ? 0.0125 : 0) ? TS_HOT
                                                                                    : TS_NORMAL;
    }
    unsigned set = get(p, c, TS_LIMITS);
    bool jeita = is(p, c, REGION, EN_JEITA);
    if (ts > T1[set & 3] - (c->ts == TS_COLD ? 0.0125 : 0))
        return TS_COLD;
    if (ts < T5[set >> 6 & 3] + (c->ts == TS_HOT ? 0.01125 : 0))
        return TS_HOT;
    if (jeita && ts > T2[set >> 2 & 3] - (c->ts == TS_COOL ? 0.013 : 0))
        return TS_COOL;
    if (jeita && ts < T3[set >> 4 & 3] + (c->ts == TS_WARM ? 0.013 : 0))
        return TS_WARM;
    return TS_NORMAL;
}

/* A resistor at a pin out of which a known current flows; that of a pin that is tied to ground is none. */
static double ohms_at(nh_part *p, int pin, double amps) {
    return amps > 0 ? nh_volts(p, pin) / amps : 0;
}

/* The charge itself, section 8.3.4. Tells whether the converter may run, and sets what it must hold. */
static bool look_at_charge(nh_part *p, chip *c, double battery, double pin_amps) {
    static const double HOURS[] = {5, 8, 12, 24}, LOWV[] = {0.3, 0.55, 0.667, 0.714};
    static const double RECHARGE[] = {0.93, 0.943, 0.952, 0.976}, VSET[] = {0, 0.943, 0.976, 1};
    static const double ISETC[] = {0, 0.2, 0.4, 1}, TOPOFF[] = {0, 15, 30, 45};
    bool may = c->good && !c->hiz && is(p, c, CONTROL, EN_CHG) && (is(p, c, CONTROL, DIS_CE) || !nh_level(p, PIN_CE));
    if (!may) {
        c->done = c->failed = c->cv_expired = false;
        c->timer = c->cv_time = c->topoff = 0;
        c->end_ticks = c->again_ticks = 0;
        c->charge = NOT_CHARGING;
        return false;
    }
    double set = 1.504 + 0.002 * (get(p, c, VFB_REG) & 0x1f), back = nh_volts(p, PIN_FB), at = nh_volts(p, PIN_SRN);
    if (c->done) {
        c->again_ticks = back < RECHARGE[get(p, c, CONTROL) >> 6] * set ? c->again_ticks + 1 : 0;
        if (c->again_ticks < TICKS(200))
            return false;
        c->done = false;
        c->timer = c->cv_time = c->topoff = 0;
        c->again_ticks = c->end_ticks = 0;
    }
    if (c->failed || c->cv_expired)
        return false;
    c->volts = set;
    double fast = amps_of(p, c, ICHG_REG, 8, 0x190);
    if (c->ts == TS_WARM) {
        double less = VSET[get(p, c, REGION) >> 5 & 3];
        c->volts = set * less;
        fast *= is(p, c, REGION, ISETH) ? 1 : 0.4;
        if (less == 0)
            return false;
    } else if (c->ts == TS_COOL) {
        fast *= ISETC[get(p, c, REGION) >> 2 & 3];
        if (fast == 0)
            return false;
    } else if (c->ts != TS_NORMAL) {
        return false;
    }
    bool stages = is(p, c, STAGES, EN_PRECHG);
    c->low = at < (c->low ? 3.0 : 2.4);
    double lowv = (LOWV[get(p, c, STAGES) >> 1 & 3] - (c->charge > PRE ? 0.05 : 0)) * set;
    bool slow = stages && back < lowv;
    double end = amps_of(p, c, ITERM, 5, 0xc8), pre = amps_of(p, c, IPRECHG, 5, 0xc8);
    c->amps_most = !slow ? fast : c->low ? TRICKLE_AMPS : pre;
    if (pin_amps > 0) {
        c->amps_most = least(c->amps_most, slow ? 0.2 * pin_amps : pin_amps);
        end = least(end, 0.1 * pin_amps);
    }
    c->input_least = volts_of(p, c, VAC_DPM, 0xd2);
    bool dpm = c->by == BY_INPUT_AMPS || c->by == BY_INPUT_VOLTS, half = is(p, c, TIMERS, EN_TMR2X);
    double counts = SECONDS * (half && (dpm || c->ts == TS_COOL || c->ts == TS_WARM) ? 0.5 : 1);
    bool runs = c->stage == RUNS && !c->over, cv = runs && c->by == BY_VOLTS;
    if (runs)
        c->timer += counts;
    if (is(p, c, TIMERS, EN_CHG_TMR) && c->timer > 3600 * (slow ? 2 : HOURS[get(p, c, TIMERS) >> 1 & 3])) {
        nh_note(p, "the battery is not full in the time that the register allows");
        c->failed = true;
        return false;
    }
    c->cv_time += cv ? SECONDS : 0;
    unsigned hours = get(p, c, CV_TMR);
    if (hours && c->cv_time > 3600.0 * hours) {
        c->cv_expired = true;
        return false;
    }
    bool ends = runs && is(p, c, STAGES, EN_TERM) && !dpm && !slow && c->ts != TS_COOL && battery < end &&
                back > RECHARGE[get(p, c, CONTROL) >> 6] * c->volts;
    c->end_ticks = ends ? c->end_ticks + 1 : 0;
    double more = 60 * TOPOFF[get(p, c, TIMERS) >> 6];
    if (c->end_ticks >= TICKS(220) || c->topoff > 0) {
        c->topoff += counts;
        if (c->topoff > more) {
            c->done = true;
            c->charge = DONE;
            return false;
        }
    }
    c->charge = c->topoff > 0 ? TOP_OFF : slow ? (c->low ? TRICKLE : PRE) : cv ? TAPER : FAST;
    return true;
}

/* Section 8.3.6. */
static bool look_at_reverse(nh_part *p, chip *c) {
    static const double MOST[] = {20, 15, 10, 5};
    bool may = is(p, c, PATH, EN_REV) && nh_volts(p, PIN_SRN) > 3 && !c->good;
    if (!may)
        return false;
    if (c->backs && (c->ts == TS_COLD || c->ts == TS_HOT)) {
        change(p, c, PATH, EN_REV, 0);
        return false;
    }
    c->volts = volts_of(p, c, VAC_REV, 0xa5);
    c->input_most = amps_of(p, c, IAC_REV, 8, 0x190) * SENSE_OHMS;
    c->amps_most = MOST[get(p, c, DISCHARGE) >> 6];
    c->rev_ticks = c->backs && c->stage == RUNS ? c->rev_ticks + 1 : 0;
    double floor = is(p, c, REV_UV, SYSREV_UV) ? 3.3 : 0.8 * c->volts;
    if (c->rev_ticks > TICKS(20) && nh_volts(p, PIN_VAC) < floor) {
        nh_note(p, "in reverse mode VAC is too low: it gives up");
        change(p, c, PATH, EN_REV, 0);
        return false;
    }
    return true;
}

static void look_at_input(nh_part *p, chip *c, double in) {
    double low = nh_volts(p, PIN_ACUV), high = nh_volts(p, PIN_ACOV);
    bool under = in < (c->good ? 3.5 : 4.2) || low < (c->good ? 1.1 : 1.15);
    bool above = in > (c->good ? 74 : 71) || high > (c->good ? 1.2 : 1.15);
    /* What it makes itself is no input. */
    bool good = !under && !above && !c->backs;
    c->good_ticks = good != c->good ? c->good_ticks + 1 : 0;
    if (c->good_ticks > (c->good ? 0 : TICKS(12))) {
        c->good = good;
        c->good_ticks = 0;
        if (good) {
            change(p, c, CONTROL, EN_HIZ, 0);
            change(p, c, PATH, EN_REV, 0);
        }
    }
    double hiz = nh_volts(p, PIN_ILIM_HIZ);
    static const double NEVER = 1e9;
    double above_at = c->hiz && !is(p, c, CONTROL, EN_HIZ) ? 0.4 : 3.7;
    c->hiz = is(p, c, CONTROL, EN_HIZ) || hiz > (is(p, c, PINS, EN_ILIM_PIN) ? above_at : NEVER);
    if (!c->alive)
        c->good = false;
    unsigned faults = (c->backs || !under ? 0u : VAC_UV) | (c->backs || !above ? 0u : VAC_OV);
    change(p, c, FAULTS, VAC_UV | VAC_OV, faults);
}

/* 24, 12 or 6 ms for each value, one after the other. */
static void measure(nh_part *p, chip *c, double in, double battery, double input, double regn) {
    static const unsigned OFF[] = {0x80, 0x40, 0x20, 0x10, 0x04, 0x02}, LAST[] = {24, 12, 6, 6};
    if (!is(p, c, ADC, ADC_EN)) {
        c->adc_ticks = c->adc_channel = 0;
        return;
    }
    while (c->adc_channel < 6 && is(p, c, CHANNELS, OFF[c->adc_channel]))
        c->adc_channel++;
    if (c->adc_channel < 6) {
        if (++c->adc_ticks < TICKS(LAST[get(p, c, ADC) >> 4 & 3]))
            return;
        double amps = between(battery / 2e-3, -10000, 10000), volts = between(input / 4e-6, -25000, 25000);
        double at = nh_volts(p, PIN_SRN), ts = regn > 1 ? nh_volts(p, PIN_TS) / regn : 0;
        switch (c->adc_channel) {
        case 0:
            regmap_set(
                p, &c->map, IAC_ADC,
                (uint16_t)nh_converted_from(p, PIN_ACP, (int32_t)(volts + (volts < 0 ? -0.5 : 0.5)), -25000, 25000));
            break;
        case 1:
            regmap_set(
                p, &c->map, IBAT_ADC,
                (uint16_t)nh_converted_from(p, PIN_SRP, (int32_t)(amps + (amps < 0 ? -0.5 : 0.5)), -10000, 10000));
            break;
        case 2:
            regmap_set(p, &c->map, VAC_ADC,
                       nh_converted(p, PIN_VAC, (unsigned)between(in / 2e-3 + 0.5, 0, 0x7fff), 0x7fff));
            break;
        case 3:
            regmap_set(p, &c->map, VBAT_ADC,
                       nh_converted(p, PIN_SRN, (unsigned)between(at / 2e-3 + 0.5, 0, 0x7fff), 0x7fff));
            break;
        case 4:
            regmap_set(p, &c->map, TS_ADC,
                       nh_converted(p, PIN_TS, (unsigned)between(ts * 1024 + 0.5, 0, 0x3ff), 0x3ff));
            break;
        default:
            regmap_set(p, &c->map, VFB_ADC,
                       nh_converted(p, PIN_FB, (unsigned)between(nh_volts(p, PIN_FB) * 1e3 + 0.5, 0, 0x7ff), 0x7ff));
        }
        c->adc_ticks = 0;
        c->adc_channel++;
        return;
    }
    c->adc_channel = 0;
    if (is(p, c, ADC, ONE_SHOT)) {
        change(p, c, ADC, ADC_EN, 0);
        change(p, c, STATUS1, ADC_DONE, ADC_DONE);
    }
}

static void watch(nh_part *p, chip *c) {
    static const double LASTS[] = {0, 40, 80, 160};
    double lasts = LASTS[get(p, c, TIMERS) >> 4 & 3];
    c->watchdog += SECONDS;
    if (!c->host || lasts == 0 || c->watchdog < lasts)
        return;
    c->host = false;
    /* What the pages mark with WATCHDOG goes back. */
    bool stays = is(p, c, CONTROL, EN_CHG_AFTER);
    regmap_set(p, &c->map, ICHG_REG, 0x640);
    change(p, c, TIMERS, EN_CHG_TMR, EN_CHG_TMR);
    regmap_set(p, &c->map, CV_TMR, 0);
    change(p, c, CONTROL, EN_HIZ | BAT_LOAD | EN_CHG, stays ? EN_CHG : 0);
    change(p, c, PINS, EN_ICHG_PIN | EN_ILIM_PIN, EN_ICHG_PIN | EN_ILIM_PIN);
    change(p, c, PATH, IAC_LOAD | EN_REV, 0);
    change(p, c, ADC, ADC_EN, 0);
}

static void show(nh_part *p, chip *c) {
    bool dpm = c->stage == RUNS && !c->over;
    unsigned one = (is(p, c, STATUS1, ADC_DONE) ? ADC_DONE : 0u) |
                   (dpm && c->by == BY_INPUT_AMPS ? (unsigned)IAC_STAT : 0u) |
                   (dpm && (c->by == BY_INPUT_VOLTS || (c->backs && c->by == BY_VOLTS)) ? (unsigned)VAC_STAT : 0u) |
                   (c->host ? 0u : (unsigned)WD_STAT) | c->charge;
    unsigned two = (c->good && !c->hiz ? (unsigned)PG_STAT : 0u) | (unsigned)c->ts << 4 | (is(p, c, MPPT, EN_MPPT));
    unsigned three = (c->cv_expired ? (unsigned)CV_EXPIRED : 0u) | (c->backs ? (unsigned)REVERSE_STAT : 0u);
    regmap_set(p, &c->map, STATUS1, one);
    regmap_set(p, &c->map, STATUS2, two);
    regmap_set(p, &c->map, STATUS3, three);
    unsigned faults = get(p, c, FAULTS), up = one & ~(unsigned)c->said_status1;
    flag(p, c, FLAG1, MASK1,
         (up & (ADC_DONE | IAC_STAT | VAC_STAT | WD_STAT)) |
             (((one ^ c->said_status1) & CHARGE_STAT) ? (unsigned)CHARGE_FLAG : 0u) |
             ((three & ~(unsigned)c->said_status3 & CV_EXPIRED) ? (unsigned)CV_FLAG : 0u));
    flag(p, c, FLAG2, MASK2,
         ((two ^ c->said_status2) & PG_STAT) | (((two ^ c->said_status2) & TS_STAT) ? (unsigned)TS_FLAG : 0u) |
             (((three ^ c->said_status3) & REVERSE_STAT) ? (unsigned)REVERSE_FLAG : 0u));
    flag(p, c, FAULT_FLAG, FAULT_MASK, faults & ~(unsigned)c->said_faults);
    c->said_status1 = (uint8_t)one;
    c->said_status2 = (uint8_t)two;
    c->said_status3 = (uint8_t)three;
    c->said_faults = (uint8_t)faults;

    unsigned pins = get(p, c, PINS);
    bool charges = c->charge > NOT_CHARGING && c->charge < DONE;
    bool wrong = c->failed || c->hot || (c->good && !c->backs && (c->ts == TS_COLD || c->ts == TS_HOT));
    bool on1 = pins & DIS_STAT ? pins & FORCE_STAT1 : charges || wrong;
    bool on2 = pins & DIS_STAT ? pins & FORCE_STAT2 : c->charge == DONE || wrong;
    bool good = pins & DIS_PG ? pins & FORCE_PG : two & PG_STAT;
    nh_drive(p, PIN_STAT1, on1 ? NH_LOW : NH_Z);
    nh_drive(p, PIN_STAT2, on2 ? NH_LOW : NH_Z);
    nh_drive(p, PIN_PG, good ? NH_LOW : NH_Z);
    nh_drive(p, PIN_CE, is(p, c, CONTROL, DIS_CE) && pins & FORCE_CE ? NH_LOW : NH_Z);
}

static void regn(nh_part *p, chip *c, bool from_in, bool from_bat) {
    if (from_in != c->regn_in)
        nh_tune(p, ELEM_RUN_IN_VOLTS, from_in ? 2 : 0);
    if (from_bat != c->regn_bat)
        nh_tune(p, ELEM_RUN_BAT_VOLTS, from_bat ? 2 : 0);
    c->regn_in = from_in;
    c->regn_bat = from_bat;
}

static void falls_asleep(nh_part *p, chip *c) {
    stop(p, c, STOPPED);
    regn(p, c, false, false);
    c->alive = c->good = c->backs = false;
    c->charge = NOT_CHARGING;
    nh_tune(p, ELEM_GROUND_CLOSED, 0);
    tune(p, ELEM_SELF_AMPS, &c->self, 0, 0);
    rests(p, c, 0);
    tune(p, ELEM_ICHARGE_AMPS, &c->icharge, 0, 0);
    tune(p, ELEM_IINPUT_AMPS, &c->iinput, 0, 0);
    static const int OUT[] = {PIN_INT, PIN_STAT1, PIN_STAT2, PIN_PG, PIN_CE};
    for (unsigned i = 0; i < sizeof OUT / sizeof OUT[0]; i++)
        nh_drive(p, OUT[i], NH_Z);
    c->silent = NH_NEVER;
}

static void look(nh_part *p, chip *c) {
    double in = nh_volts(p, PIN_VAC), bat = nh_volts(p, PIN_SRN);
    if (in < (c->alive ? 3.5 : 4.2) && bat < (c->alive ? 2.6 : 3)) {
        if (c->alive)
            falls_asleep(p, c);
        return;
    }
    if (!c->alive) {
        regmap_reset(p, &c->map, 0);
        c->alive = true;
        c->host = c->hot = c->done = c->failed = c->cv_expired = c->over = false;
        c->said_status1 = WD_STAT;
        c->said_status2 = c->said_status3 = c->said_faults = 0;
        c->ts = TS_NORMAL;
        c->watchdog = c->timer = 0;
        c->ocp_ticks = 0;
    }
    double supply = nh_volts(p, PIN_REGN), drive = nh_volts(p, PIN_DRV_SUP);
    double battery = (nh_volts(p, PIN_SRP) - bat) / SENSE_OHMS, input = nh_volts(p, PIN_ACP) - nh_volts(p, PIN_ACN);
    double burnt = (in - supply) * nh_amps(p, ELEMENT_FROM_IN) +
                   (bat - supply) * (nh_amps(p, ELEMENT_FROM_BAT) + nh_amps(p, ELEMENT_FROM_BAT2));
    c->hot = nh_ambient(p) + THETA * burnt > (c->hot ? 135 : 150);
    look_at_input(p, c, in);
    unsigned ts = warmth(p, c, supply);
    c->ts_ticks = ts != c->ts && ts == c->ts_wants ? c->ts_ticks + 1 : 0;
    c->ts_wants = ts;
    if (c->ts_ticks >= TICKS(25))
        c->ts = (uint8_t)ts;

    /* The two pins that set a limit show the current as well. A little always flows, for the resistor must be known. */
    double shows = battery > 0 && !c->backs ? ICHG_GAIN * battery : 0;
    double takes = input > 0 && !c->backs ? ILIM_GAIN * input : 0;
    double ohms = ohms_at(p, PIN_ICHG, c->icharge), ohms_in = ohms_at(p, PIN_ILIM_HIZ, c->iinput);
    double pin_amps = 0;
    if (is(p, c, PINS, EN_ICHG_PIN) && ohms > SHORT_OHMS)
        pin_amps = VREF_PIN / (ICHG_GAIN * ohms);
    tune(p, ELEM_ICHARGE_AMPS, &c->icharge, c->regn_in ? most(shows, 2e-6) : 0, 0.02);
    tune(p, ELEM_IINPUT_AMPS, &c->iinput, c->regn_in ? most(takes, 2e-6) : 0, 0.02);

    bool charges = look_at_charge(p, c, battery, pin_amps);
    if (!charges && (c->charge != DONE || !c->done))
        c->charge = NOT_CHARGING;
    bool backs = !charges && !c->hiz && look_at_reverse(p, c);
    if (charges) {
        c->input_most = amps_of(p, c, IAC_DPM, 8, 0x190) * SENSE_OHMS;
        if (is(p, c, PINS, EN_ILIM_PIN) && ohms_in > SHORT_OHMS)
            c->input_most = least(c->input_most, VREF_PIN / (ILIM_GAIN * ohms_in));
    }
    bool wants = (charges || backs) && !c->hot;
    if (c->stage != STOPPED && (!wants || backs != c->backs))
        stop(p, c, STOPPED);
    c->backs = backs;
    if (wants && c->stage == STOPPED)
        c->stage = RESTS;
    c->ocp_ticks -= c->ocp_ticks > 0;
    bool fed = supply > (c->stage > RESTS ? 3.3 : 3.55) && drive > (c->stage > RESTS ? 3.5 : 3.7) && drive < 13.2;
    if (c->stage > RESTS && !fed)
        stop(p, c, RESTS);
    /* Figures 9-5 and 9-14: 40 ms with a charger, 145 ms the other way. */
    c->start_ticks = c->stage == RESTS && fed && !c->ocp_ticks ? c->start_ticks + 1 : 0;
    if (c->start_ticks > TICKS(c->backs ? 143 : 26)) {
        c->stage = LEARNS;
        c->looks = c->pulses = c->pause = 0;
        c->learned = c->idle = 0;
        c->seconds = period_of(p);
        c->steps = c->next_step = 0;
        c->began = c->sensed = nh_now(p);
        c->sums[IN] = c->sums[BAT] = c->sense[IN] = c->sense[BAT] = 0;
        c->period = c->began + 20 * NH_US;
        add(c, 0, L1, true);
        add(c, 0, L2, true);
        add(c, 10e-6, L1, false);
        add(c, 10e-6, L2, false);
    }
    bool adc = is(p, c, ADC, ADC_EN);
    /* Section 8.3.1: the chip lives on VAC or on SRN. In reverse mode it takes VAC as soon as that stands. */
    bool risen = backs && in > (c->regn_in ? 3.5 : 4.2);
    regn(p, c, risen || (c->good && !c->hiz && is(p, c, CONTROL, EN_CHG)),
         (backs && !risen) || (adc && !c->good && !backs));
    nh_tune(p, ELEM_GROUND_CLOSED, c->good && !c->hiz);
    tune(p, ELEM_SELF_AMPS, &c->self, (in > 4.2 && !c->backs ? 0.75e-3 : 0) + (is(p, c, PATH, IAC_LOAD) ? 16e-3 : 0),
         0);
    double load = is(p, c, CONTROL, BAT_LOAD) || (c->over && !c->backs) ? 16e-3 : 0;
    rests(p, c, load + (c->backs ? 0.75e-3 : adc && !c->good ? 500e-6 : 17e-6));

    measure(p, c, in, battery, input, supply);
    watch(p, c);
    bool ocp = c->ocp_ticks > 0,
         bad = (c->regn_in || c->regn_bat ? supply > 3.55 && !(drive > 3.5 && drive < 13.2) : 0);
    change(p, c, FAULTS, BAT_OCP | BAT_OV | TSHUT | EXPIRED | DRV_OKZ,
           (ocp ? BAT_OCP : 0) | (c->over && !c->backs && c->stage == RUNS ? BAT_OV : 0) | (c->hot ? TSHUT : 0) |
               (c->failed ? EXPIRED : 0) | (bad || (!c->good && !adc && !c->backs) ? DRV_OKZ : 0));
    show(p, c);
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}

static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    (void)value;
    if (address == STATUS1)
        change(p, c, STATUS1, ADC_DONE, 0);
}

/* The registers hold no less and no more than what they are clamped to. */
static void clamp(nh_part *p, chip *c, unsigned address, unsigned low, unsigned high) {
    unsigned n = get(p, c, address) >> 2;
    regmap_set(p, &c->map, address, (n < low ? low : n > high ? high : n) << 2);
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == PATH && value & REG_RST) {
        unsigned pointer = c->map.pointer;
        regmap_reset(p, &c->map, pointer);
        c->host = false;
        return;
    }
    if (!c->host || (address == CONTROL && value & WD_RST))
        c->watchdog = 0;
    c->host = true;
    switch (address) {
    case ICHG_REG:
    case IAC_DPM:
    case IAC_REV:
        clamp(p, c, address, 8, 0x190);
        break;
    case VAC_DPM:
        clamp(p, c, address, 0xd2, 0xcb2);
        break;
    case VAC_REV:
        clamp(p, c, address, 0xa5, 0xcb2);
        break;
    case IPRECHG:
    case ITERM:
        clamp(p, c, address, 5, 0xc8);
        break;
    case MPPT:
        if (value & EN_MPPT)
            nh_note(p, "the search for the best voltage of a panel (EN_MPPT) is not in this model");
        change(p, c, MPPT, FORCE_SWEEP, 0);
        break;
    default:
        break;
    }
}

/* ----------------------------------------------------------------- callbacks */

static void plan(nh_part *p, const chip *c) {
    nh_time next = c->tick < c->silent ? c->tick : c->silent;
    if (c->stage > RESTS) {
        next = c->period < next ? c->period : next;
        if (c->next_step < c->steps && c->plan[c->next_step].at < next)
            next = c->plan[c->next_step].at;
    }
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    c->silent = c->period = NH_NEVER;
    c->tick = nh_now(p) + TICK;
    plan(p, c);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    if (now >= c->silent) {
        c->silent = NH_NEVER;
        nh_drive(p, PIN_INT, NH_Z);
    }
    while (c->stage > RESTS && c->next_step < c->steps && c->plan[c->next_step].at <= now) {
        const step *s = &c->plan[c->next_step++];
        sense(p, c);
        set_gate(p, c, s->gate, s->on);
    }
    if (now >= c->tick) {
        c->tick = now + TICK;
        look(p, c);
    }
    if (c->stage > RESTS && now >= c->period)
        convert(p, c);
    while (c->stage > RESTS && c->next_step < c->steps && c->plan[c->next_step].at <= now) {
        const step *s = &c->plan[c->next_step++];
        sense(p, c);
        set_gate(p, c, s->gate, s->on);
    }
    plan(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    (void)port;
    return ((chip *)state)->alive && regmap_start(p, state, &((chip *)state)->map, read);
}
static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (!c->map.addressed && !regmap_find(byte, true))
        return false;
    return regmap_write(p, state, &c->map, byte);
}
static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return regmap_next(p, state, &((chip *)state)->map);
}
static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    regmap_stop(p, state, &((chip *)state)->map);
}

const nh_model bq25756 = {
    .name = "bq25756",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
