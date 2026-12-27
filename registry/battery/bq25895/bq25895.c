/* TI BQ25895, after the datasheet SLUSC88A. One loop for the converter, once in a period: the same two switches bring
 * the coil to the current that SYS needs from PMID, or that PMID needs from SYS. Everything else looks around ten
 * thousand times a second: the input, the charge, the cell, and what the registers say of it. */
#include "nh_model.h"

#define REGMAP_NEXT 1
#include "model/regmap/regmap.h"

#define TICK (100 * NH_US)
#define SECONDS 100e-6 /* the same */
#define TICKS(ms) ((ms) * 10)

enum { LAST = 0x14 };
/* The registers and their bits, pages 33 to 49. */
enum { INPUT = 0x00, HIZ = 0x80, EN_ILIM = 0x40 };
enum { BOOST_TS = 0x01, BCOLD = 0x20 };
enum { MODES = 0x02, CONV_START = 0x80, CONV_RATE = 0x40, SLOW = 0x20, FORCE_DPDM = 0x02, AUTO_DPDM = 0x01 };
enum { SYSTEM = 0x03, BAT_LOAD = 0x80, WD_RST = 0x40, OTG_CONFIG = 0x20, CHG_CONFIG = 0x10 };
enum { FAST = 0x04, PRECHARGE = 0x05, VOLTS = 0x06, BATLOWV = 0x02, VRECHG = 0x01 };
enum { TIMERS = 0x07, EN_TERM = 0x80, STAT_DIS = 0x40, EN_TIMER = 0x08 };
enum { COMP = 0x08 };
enum { SHIP = 0x09, TMR2X = 0x40, BATFET_DIS = 0x20, BATFET_DLY = 0x08, BATFET_RST_EN = 0x04 };
enum { BOOST = 0x0a, STATUS = 0x0b, FAULT = 0x0c, WD_FAULT = 0x80, BOOST_FAULT = 0x40, BAT_FAULT = 0x08 };
enum { VINDPM = 0x0d, FORCE_VINDPM = 0x80, BATV = 0x0e, THERM_STAT = 0x80, SYSV = 0x0f, TSPCT = 0x10, VBUSV = 0x11 };
enum { ICHGR = 0x12, LIMITS = 0x13, VDPM_STAT = 0x80, IDPM_STAT = 0x40, ID = 0x14, REG_RST = 0x80 };
/* VBUS_STAT, table 3. */
enum { NO_INPUT, SDP, CDP, DCP, ADJUSTABLE, UNKNOWN, OTHER, OUT };
/* CHRG_FAULT and NTC_FAULT, page 45. */
enum { INPUT_FAULT = 1, TOO_HOT = 2, TIMED_OUT = 3 };
enum { TS_COLD = 1, TS_HOT = 2, BOOST_COLD = 5, BOOST_HOT = 6 };

/* Of the resistors. */
#define ILIM_SOURCE_OHMS 1000.0
#define ILIM_AMP_OHMS 355.0
#define ILIM_SHORT_OHMS 50.0 /* an estimate */

#define UVLO 3.6
#define BAT_UVLO 2.3
#define SLEEPS 0.065
#define WAKES 0.25
#define TOO_MUCH 14.3
#define ENOUGH 13.75
#define BAD_SOURCE 3.8
#define BAD_AMPS 30e-3
#define DEPLETED 2.3
#define REVIVED 2.5
#define SHORTED 2.0
#define SHORT_AMPS 0.1
#define MOST_AMPS 9.0 /* out of the cell */
#define SHUTDOWN 160.0
#define COOL 130.0
#define THETA 32.2
#define BOOST_LEAVES 2.75
#define BOOST_OVER 5.9
/* Estimates: the page has no number for them. */
#define COIL_MOST 7.0
#define BOOST_MOST 4.0 /* out of VBUS or PMID */
#define HEAVY 8        /* periods: long enough for the capacitors behind VBUS */
#define END_MS 20

/* The converter. */
#define HENRIES 1.6e-6 /* between the 1 uH and 2.2 uH that the maker names */
#define SYS_GAIN 8.0   /* amperes for each volt that is missing */
#define SYS_LAG 30e-6
#define OUT_GAIN 6.0
#define OUT_LAG 50e-6
#define WIDEST 0.97

typedef enum source { NONE, SETTLES, PROBED, CONTACTS, PRIMARY, SECONDARY, DIVIDERS, FIT, POOR } source;
typedef enum charge { REST, CHARGES, DONE, FAILED } charge;

typedef struct chip {
    regmap map;
    bool alive, over, hot, depleted, off, backs, runs, busy, host, tripped;
    uint8_t latched, shown_fault, type, ntc;
    source source;
    charge charge;
    uint32_t source_ticks, boost_ticks, end_ticks, again_ticks, qon_ticks, off_ticks, ship_ticks, adc_ticks, blink;
    double watchdog, timer; /* s */
    double input_most;      /* A, with what the source bears */
    double limit, cool;     /* of the charge */
    double ilim, up, self, rest;
    double idle; /* volts of the source without a load */
    nh_time tick, period, silent;

    double hertz, aim, share, against, amps, integral;
    uint8_t heavy; /* and in which too much was taken */
    uint8_t calm;  /* periods in which nothing had to change */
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

/* Small changes wait, for each costs a new solution of the circuit. */
static void tune(nh_part *p, int param, double *was, double to, double calm) {
    double by = to > *was ? to - *was : *was - to;
    if (by == 0 || (by < calm * *was && to != 0))
        return;
    *was = to;
    nh_tune(p, param, to);
}

static void interrupt(nh_part *p, chip *c) {
    nh_drive(p, PIN_INT, NH_LOW);
    c->silent = nh_now(p) + 256 * NH_US;
}

static void go(chip *c, source to) {
    c->source = to;
    c->source_ticks = 0;
}

/* A fault stays in the register until it has been read, and until then no other one makes a pulse. */
static void fault(nh_part *p, chip *c, unsigned now) {
    unsigned fresh = now & ~(unsigned)c->shown_fault;
    if (fresh && !(c->latched & 0x7f))
        interrupt(p, c);
    c->shown_fault = (uint8_t)now;
    c->latched |= (uint8_t)(now & 0xf8);
    regmap_set(p, &c->map, FAULT, c->latched | (now & 7));
}

/* ----------------------------------------------------------------- converter */

/* As long as nothing changes it looks at every fourth period only, which saves most of the time that all this takes. */
static void next_period(nh_part *p, chip *c) {
    nh_time period = (nh_time)(1e12 / c->hertz) + 1, early = period / 256;
    /* Upwards the coil starts from nothing when a load comes: whoever looks away finds a voltage that has fallen. */
    c->period = ((nh_now(p) + early) / period + (c->calm < 32 || c->backs ? 1 : 4)) * period - early;
}

static void open(nh_part *p, chip *c) {
    if (c->busy)
        nh_tune(p, ELEM_STAGE_ON, 0);
    c->busy = false;
    c->period = NH_NEVER;
}

static void close(nh_part *p, chip *c, double hertz) {
    c->busy = true;
    c->hertz = hertz;
    c->share = -1;
    c->integral = 0;
    c->calm = 0;
    c->amps = nh_amps(p, ELEMENT_SENSE);
    c->against = nh_volts(p, PIN_SYS);
    /* The runtime counts in picoseconds: 666667 of them are a period. */
    nh_tune(p, ELEM_STAGE_HERTZ, 1e12 / ((double)(nh_time)(1e12 / hertz) + 1));
    next_period(p, c);
}

/* Just before a period begins. */
static void convert(nh_part *p, chip *c) {
    double step = 1 / c->hertz, amps = nh_amps(p, ELEMENT_SENSE), high = nh_volts(p, PIN_PMID),
           sys = nh_volts(p, PIN_SYS);
    if (c->share >= 0)
        c->against += 0.7 * (c->share * high - HENRIES * (amps - c->amps) / step - c->against);
    c->against = between(c->against, 0, high);
    c->amps = amps;

    double gain = c->backs ? OUT_GAIN : SYS_GAIN, lag = c->backs ? OUT_LAG : SYS_LAG;
    double most =
        c->backs ? COIL_MOST * sys / (high > sys ? high : sys) : c->input_most * high / (sys > 0.5 ? sys : 0.5);
    most = most < COIL_MOST ? most : COIL_MOST;
    /* Nor may a short circuit at the socket. */
    c->heavy = c->backs && nh_amps(p, ELEMENT_GATE) < -BOOST_MOST ? c->heavy + 1 : 0;
    if (c->heavy >= HEAVY) {
        nh_tune(p, ELEM_GATE_CLOSED, 0);
        c->tripped = true;
        c->heavy = 0;
    }
    /* What has pulled VBUS down must not empty the cell. */
    if (!c->backs && nh_volts(p, PIN_VBUS) < sys) {
        nh_tune(p, ELEM_GATE_CLOSED, 0);
        open(p, c);
        c->runs = false;
        go(c, NONE);
        c->type = NO_INPUT;
        change(p, c, VBUSV, 0x80, 0);
        interrupt(p, c);
        return;
    }
    /* Upwards the coil may bring back what is too much. */
    double least = c->backs ? -2 : 0;
    double missing = c->aim - (c->backs ? high : sys), calm = 0.001 * c->aim;
    missing = missing > calm ? missing - calm : missing < -calm ? missing + calm : 0;
    double asked = gain * missing + c->integral;
    /* Down to SYS nothing of it is left when the voltage stays too high without a load, or it would wait there: the
     * coil brings nothing back. */
    if ((asked < most || missing < 0) && (asked > least || missing > 0 || !c->backs))
        c->integral = between(c->integral + gain * missing * step / lag, least, most);
    asked = between(asked, least, most);
    if (c->backs)
        asked = -asked * (sys > 1 ? high / sys : high);
    double share = high > 0.5 ? (c->against + 0.6 * HENRIES * (asked - amps) / step) / high : 0;
    share = between(share, c->backs ? 0.1 : 0, WIDEST);
    double by = share > c->share ? share - c->share : c->share - share;
    bool changes = by > 0.0005 || c->share < 0;
    c->calm = changes || missing != 0 ? 0 : c->calm + (c->calm < 32);
    next_period(p, c);
    if (changes) {
        if (c->share < 0)
            nh_tune(p, ELEM_STAGE_ON, 1);
        c->share = share;
        nh_tune(p, ELEM_STAGE_DUTY, share);
    }
}

/* ----------------------------------------------------------------- the input */

static void quiet_lines(nh_part *p) {
    nh_tune(p, ELEM_SOURCE_P_CLOSED, 0);
    nh_tune(p, ELEM_SOURCE_M_CLOSED, 0);
    nh_tune(p, ELEM_CONTACT_P_CLOSED, 0);
    nh_tune(p, ELEM_DOWN_M_CLOSED, 0);
    nh_tune(p, ELEM_SINK_P_AMPS, 0);
    nh_tune(p, ELEM_SINK_M_AMPS, 0);
}

static void found(nh_part *p, chip *c, unsigned type, double amps) {
    quiet_lines(p);
    nh_drive(p, PIN_DSEL, type == DCP ? NH_LOW : NH_Z);
    c->type = (uint8_t)type;
    change(p, c, INPUT, 0x3f, (unsigned)((amps - 0.1) / 0.05 + 0.5));
    change(p, c, MODES, FORCE_DPDM, 0);
    go(c, FIT);
    interrupt(p, c);
}

static bool within(double x, double low, double high) {
    return x > low && x < high;
}

/* Dividers of chargers that are older than the standard, table 1. */
static void dividers(nh_part *p, chip *c) {
    double dp = nh_volts(p, PIN_DP), dm = nh_volts(p, PIN_DM);
    bool p27 = within(dp, 2.55, 2.85), m27 = within(dm, 2.55, 2.85), p20 = within(dp, 1.85, 2.15);
    bool m20 = within(dm, 1.85, 2.15), both12 = within(dp, 1.05, 1.35) && within(dm, 1.05, 1.35);
    if (p27 && m27)
        found(p, c, OTHER, 2.4);
    else if (p27 && m20)
        found(p, c, OTHER, 2.1);
    else if (both12)
        found(p, c, OTHER, 2);
    else if (p20 && m27)
        found(p, c, OTHER, 1);
    else
        found(p, c, UNKNOWN, 0.5);
}

static void ask(nh_part *p, chip *c) {
    nh_drive(p, PIN_DSEL, NH_LOW);
    nh_tune(p, ELEM_CONTACT_P_CLOSED, 1);
    nh_tune(p, ELEM_DOWN_M_CLOSED, 1);
    go(c, CONTACTS);
}

static void look_at_source(nh_part *p, chip *c, double in, double bat) {
    bool there = in > UVLO && in > bat + (c->source >= FIT ? SLEEPS : WAKES) && !is(p, c, INPUT, HIZ);
    if (!there || c->backs) {
        if (c->source != NONE) {
            quiet_lines(p);
            nh_drive(p, PIN_DSEL, NH_Z);
            change(p, c, MODES, FORCE_DPDM, 0);
            interrupt(p, c);
        }
        go(c, NONE);
        c->type = NO_INPUT;
        change(p, c, VBUSV, 0x80, 0);
        return;
    }
    c->source_ticks++;
    switch (c->source) {
    case NONE:
        if (is(p, c, SHIP, BATFET_DIS)) {
            change(p, c, SHIP, BATFET_DIS, 0);
            c->off = false;
        }
        go(c, SETTLES);
        break;
    case SETTLES:
        c->idle = in;
        if (c->source_ticks >= TICKS(220))
            go(c, PROBED);
        break;
    case PROBED:
        if (c->source_ticks < TICKS(30))
            break;
        if (in < BAD_SOURCE || c->over) {
            go(c, POOR);
            break;
        }
        change(p, c, VBUSV, 0x80, 0x80);
        interrupt(p, c);
        /* The voltage without a load decides how far it may fall. */
        if (!is(p, c, VINDPM, FORCE_VINDPM)) {
            double less = (get(p, c, BOOST_TS) & 0x1f) * 0.1 * (c->idle > 6 ? 2 : 1);
            change(p, c, VINDPM, 0x7f, (unsigned)((between(c->idle - less, 3.9, 15.3) - 2.6) / 0.1 + 0.5));
        }
        c->input_most = 0.05;
        if (is(p, c, MODES, AUTO_DPDM))
            ask(p, c);
        else
            go(c, FIT);
        break;
    case CONTACTS:
        if (c->source_ticks > 20 && nh_volts(p, PIN_DP) < 0.8) {
            quiet_lines(p);
            nh_tune(p, ELEM_SOURCE_P_CLOSED, 1);
            nh_tune(p, ELEM_SINK_M_AMPS, 100e-6);
            go(c, PRIMARY);
        } else if (c->source_ticks >= TICKS(500)) {
            quiet_lines(p);
            go(c, DIVIDERS);
        }
        break;
    case DIVIDERS:
        if (c->source_ticks >= TICKS(1))
            dividers(p, c);
        break;
    case PRIMARY:
        /* The standard has 40 ms for each of the two. */
        if (c->source_ticks < TICKS(40))
            break;
        if (nh_volts(p, PIN_DM) < 0.325) {
            found(p, c, SDP, 0.5);
            break;
        }
        quiet_lines(p);
        nh_tune(p, ELEM_SOURCE_M_CLOSED, 1);
        nh_tune(p, ELEM_SINK_P_AMPS, 100e-6);
        go(c, SECONDARY);
        break;
    case SECONDARY:
        if (c->source_ticks < TICKS(40))
            break;
        if (nh_volts(p, PIN_DP) > 0.325)
            found(p, c, DCP, 3.25);
        else
            found(p, c, CDP, 1.5);
        break;
    case FIT:
        if (is(p, c, MODES, FORCE_DPDM))
            ask(p, c);
        break;
    case POOR:
        if (c->source_ticks >= TICKS(2000))
            go(c, PROBED);
        break;
    }
}

/* Resistance at ILIM. */
static double ilim_ohms(nh_part *p, const chip *c) {
    double at = nh_volts(p, PIN_ILIM);
    double found = c->ilim - at > 1e-5 ? ILIM_SOURCE_OHMS * at / (c->ilim - at) : 1e9;
    return found > 1 ? found : 1;
}

/* What may be taken from the input: the lower of the register and the pin, and less while its voltage is too low. */
static double input_limit(nh_part *p, chip *c, double in, double sys, double taken) {
    double set = 0.1 + (get(p, c, INPUT) & 0x3f) * 0.05, ohms = ilim_ohms(p, c);
    if (is(p, c, INPUT, EN_ILIM) && ohms > ILIM_SHORT_OHMS && ILIM_AMP_OHMS / ohms < set)
        set = ohms > 1e6 ? 0 : ILIM_AMP_OHMS / ohms;
    double shown = taken > 0 && ohms < 1e6 ? taken * ohms / ILIM_AMP_OHMS * 0.8 * (1 + ILIM_SOURCE_OHMS / ohms) : 0;
    tune(p, ELEM_ILIM_VOLTS, &c->ilim, shown > 0.05 ? shown : 0.05, 0.01);
    change(p, c, LIMITS, 0x3f, set > 0.1 ? (unsigned)((set - 0.1) / 0.05 + 0.5) : 0);

    double floor = 2.6 + (get(p, c, VINDPM) & 0x7f) * 0.1, step = (in - floor) * 0.05;
    if (step < 0 && c->input_most > taken)
        c->input_most = taken;
    c->input_most += between(step, -0.02, 5e-3);
    double top = sys < 2.2 && set > 0.2 ? 0.2 : set;
    c->input_most = between(c->input_most, 1e-3, top > 1e-3 ? top : 1e-3);
    change(p, c, LIMITS, VDPM_STAT, in < floor + 0.05 && c->input_most < 0.98 * top ? VDPM_STAT : 0);
    change(p, c, LIMITS, IDPM_STAT, c->input_most >= 0.98 * top && taken > 0.95 * top ? IDPM_STAT : 0);
    return set;
}

/* ------------------------------------------------------------------- the cell */

static double charge_volts(nh_part *p, const chip *c, double amps) {
    double set = 3.84 + between(get(p, c, VOLTS) >> 2, 0, 0x30) * 0.016;
    double more = amps * (get(p, c, COMP) >> 5) * 0.02, most = (get(p, c, COMP) >> 2 & 7) * 0.032;
    return set + (more < most ? more : most);
}

static double low_volts(nh_part *p, const chip *c) {
    return is(p, c, VOLTS, BATLOWV) ? 3.0 : 2.8;
}

/* Page 23: it starts within the narrow window and goes on within the wide one. */
static void look_at_warmth(nh_part *p, chip *c) {
    double regn = nh_volts(p, PIN_REGN), ts = regn > 2 ? nh_volts(p, PIN_TS) / regn : 0.6;
    if (c->backs) {
        static const double HOT[] = {0.3475, 0.3775, 0.3125, 0};
        c->ntc = ts > (is(p, c, BOOST_TS, BCOLD) ? 0.8 : 0.77) ? BOOST_COLD
                 : ts < HOT[get(p, c, BOOST_TS) >> 6]          ? BOOST_HOT
                                                               : 0;
        return;
    }
    if (c->source < FIT) {
        c->ntc = 0;
        return;
    }
    c->ntc = ts > (c->ntc == TS_COLD ? 0.7285 : 0.7325)  ? TS_COLD
             : ts < (c->ntc == TS_HOT ? 0.4825 : 0.4475) ? TS_HOT
                                                         : 0;
}

/* Section 8.2.7: what the cell gets. Returns 0 if it gets nothing. */
static double look_at_charge(nh_part *p, chip *c, double bat, double amps, bool limited) {
    static const double HOURS[] = {5, 8, 12, 20};
    bool may = c->runs && !c->off && is(p, c, SYSTEM, CHG_CONFIG) && !nh_level(p, PIN_CE) && (get(p, c, FAST) & 0x7f);
    if (!may) {
        c->charge = REST;
        c->timer = 0;
        c->end_ticks = c->again_ticks = 0;
        return 0;
    }
    double full = charge_volts(p, c, amps), again = full - (is(p, c, VOLTS, VRECHG) ? 0.2 : 0.1);
    double low = low_volts(p, c);
    bool slow = bat < (c->limit > 0 && c->charge == CHARGES ? low - 0.2 : low) || bat < SHORTED;
    double set = bat < SHORTED ? SHORT_AMPS
                 : slow        ? 0.064 * (1 + (get(p, c, PRECHARGE) >> 4))
                               : 0.064 * between(get(p, c, FAST) & 0x7f, 0, 0x4f);
    if (c->charge == REST || (c->charge == DONE && c->again_ticks >= TICKS(20))) {
        c->charge = CHARGES;
        c->timer = 0;
        c->end_ticks = c->again_ticks = 0;
    }
    if (c->charge == DONE)
        c->again_ticks = bat < again ? c->again_ticks + 1 : 0;
    if (c->charge != CHARGES || c->ntc || bat > 1.04 * full)
        return 0;
    if (is(p, c, TIMERS, EN_TIMER))
        c->timer += SECONDS * (limited && is(p, c, SHIP, TMR2X) ? 0.5 : 1);
    if (c->timer > 3600 * (slow ? 4 : HOURS[get(p, c, TIMERS) >> 1 & 3])) {
        nh_note(p, "the cell is not full in the time that the register allows");
        c->charge = FAILED;
        return 0;
    }
    double end = 0.064 * (1 + (get(p, c, PRECHARGE) & 15));
    bool ends = is(p, c, TIMERS, EN_TERM) && !slow && !limited && bat > again && amps < end;
    c->end_ticks = ends ? c->end_ticks + 1 : 0;
    if (c->end_ticks >= TICKS(END_MS)) {
        c->charge = DONE;
        interrupt(p, c);
        return 0;
    }
    return set;
}

/* The transistor between the cell and SYS, sections 8.2.10 and 8.2.15. */
static void look_at_cell(nh_part *p, chip *c, double bat) {
    if (c->source == NONE && bat < DEPLETED)
        c->depleted = true;
    if (c->depleted && bat > REVIVED && c->source != NONE)
        c->depleted = false;
    bool wants = is(p, c, SHIP, BATFET_DIS);
    c->ship_ticks = wants && !c->off ? c->ship_ticks + 1 : 0;
    /* 10 to 15 s, if it is asked to wait. */
    if (wants && !c->off && (!is(p, c, SHIP, BATFET_DLY) || c->ship_ticks >= TICKS(12500)))
        c->off = true;
    else if (!wants)
        c->off = false;
    if (!c->off && nh_amps(p, ELEMENT_LINK) > MOST_AMPS) {
        nh_note(p, "SYS takes more than 9 A: the cell is cut off");
        change(p, c, SHIP, BATFET_DIS, BATFET_DIS);
        c->off = true;
        interrupt(p, c);
    }
    c->qon_ticks = nh_level(p, PIN_QON) ? 0 : c->qon_ticks + 1;
    if (c->off && c->qon_ticks >= TICKS(1750)) {
        change(p, c, SHIP, BATFET_DIS, 0);
        c->off = false;
        c->qon_ticks = 0;
    }
    if (c->source == NONE && !c->off && is(p, c, SHIP, BATFET_RST_EN) && c->qon_ticks == TICKS(15000))
        c->off_ticks = TICKS(450);
    c->off_ticks -= c->off_ticks > 0;
    static const double SHUT = 0, OPEN = 1;
    nh_tune(p, ELEM_LINK_CLOSED, c->off || c->depleted || c->off_ticks ? SHUT : OPEN);
}

/* Section 8.2.5. */
static bool look_at_boost(nh_part *p, chip *c, double in, double bat, unsigned *faults) {
    bool may = is(p, c, SYSTEM, OTG_CONFIG) && nh_level(p, PIN_OTG) && !c->off && !c->depleted && !c->hot;
    if (!c->backs) {
        may = may && c->source == NONE && in < bat + SLEEPS && bat > low_volts(p, c);
        c->boost_ticks = may ? c->boost_ticks + 1 : 0;
        return c->boost_ticks >= TICKS(30);
    }
    if (may && c->boost_ticks++ > TICKS(30 + 5) && (in > BOOST_OVER || c->tripped || bat < BOOST_LEAVES)) {
        nh_note(p, "5 V out of the cell: too much is taken, or the cell is too low");
        *faults |= BOOST_FAULT;
        /* The next 30 ms count from here. */
        c->boost_ticks = 0;
        c->tripped = false;
        return false;
    }
    return may && !c->ntc;
}

/* ------------------------------------------------------------- what it says */

/* The seven bits of the converter, of which the greatest stands for all above. */
static unsigned steps(nh_part *p, int pin, double x, double offset, double step) {
    return nh_converted(p, pin, (unsigned)between((x - offset) / step + 0.5, 0, 127), 127);
}

/* Up to a second for all five; the page has 8 ms as typical value of one. */
static void measure(nh_part *p, chip *c, double in, double bat, double sys, double amps) {
    if (!is(p, c, MODES, CONV_START | CONV_RATE)) {
        c->adc_ticks = 0;
        return;
    }
    change(p, c, MODES, CONV_START, CONV_START);
    if (++c->adc_ticks < TICKS(1000))
        return;
    c->adc_ticks = 0;
    bool wide = c->source >= FIT || c->backs;
    double least = wide ? 0 : 3 + (get(p, c, SYSTEM) >> 1 & 7) * 0.1, regn = nh_volts(p, PIN_REGN);
    change(p, c, BATV, 0x7f, steps(p, PIN_BAT, bat > least ? bat : least, 2.304, 0.02));
    change(p, c, SYSV, 0x7f, steps(p, PIN_SYS, sys > least ? sys : least, 2.304, 0.02));
    change(p, c, TSPCT, 0x7f, regn > 2 ? steps(p, PIN_TS, nh_volts(p, PIN_TS) / regn, 0.21, 0.00465) : 0);
    change(p, c, VBUSV, 0x7f, wide ? steps(p, PIN_VBUS, in, 2.6, 0.1) : 0);
    change(p, c, ICHGR, 0x7f, c->charge == CHARGES && bat > SHORTED ? steps(p, PIN_BAT, amps, 0, 0.05) : 0);
    change(p, c, MODES, CONV_START, is(p, c, MODES, CONV_RATE) ? CONV_START : 0);
}

static void watch(nh_part *p, chip *c, unsigned *faults) {
    static const double LASTS[] = {0, 40, 80, 160};
    double lasts = LASTS[get(p, c, TIMERS) >> 4 & 3];
    if (!c->host) {
        *faults |= WD_FAULT;
        return;
    }
    c->watchdog += SECONDS;
    if (lasts == 0 || c->watchdog < lasts)
        return;
    c->host = false;
    *faults |= WD_FAULT;
    interrupt(p, c);
    unsigned input = get(p, c, INPUT), offset = get(p, c, BOOST_TS), ship = get(p, c, SHIP), vindpm = get(p, c, VINDPM);
    unsigned modes = get(p, c, MODES), system = get(p, c, SYSTEM);
    for (unsigned i = INPUT; i <= VINDPM; i++)
        if (i < STATUS || i > FAULT)
            regmap_set(p, &c->map, i, REGMAP[regmap_own(p, i)].reset);
    /* Pages 32 to 46: these stay. */
    regmap_set(p, &c->map, INPUT, input);
    regmap_set(p, &c->map, VINDPM, vindpm);
    change(p, c, BOOST_TS, 0x1f, offset);
    change(p, c, SHIP, BATFET_DIS | BATFET_DLY | BATFET_RST_EN, ship);
    change(p, c, MODES, 0xff & ~SLOW, modes);
    change(p, c, SYSTEM, 0x0e, system);
}

static void show(nh_part *p, chip *c, double bat) {
    unsigned stands = c->charge == CHARGES ? (bat < low_volts(p, c) ? 1 : 2) : c->charge == DONE ? 3 : 0;
    double least = 3 + (get(p, c, SYSTEM) >> 1 & 7) * 0.1;
    bool good = c->source == FIT;
    unsigned type = c->backs ? OUT : good ? c->type : NO_INPUT;
    regmap_set(p, &c->map, STATUS, type << 5 | stands << 3 | (good ? 4u : 0) | 2u | (bat < least));
    c->blink = (c->blink + 1) % TICKS(1000);
    bool wrong = c->charge == FAILED || (c->charge == CHARGES && c->ntc) || (c->over && c->source != NONE) ||
                 (c->backs && c->ntc);
    bool lit = wrong ? c->blink < TICKS(500) : c->charge == CHARGES;
    nh_drive(p, PIN_STAT, lit && !is(p, c, TIMERS, STAT_DIS) ? NH_LOW : NH_Z);
}

/* ------------------------------------------------------------------ all of it */

static void sleep(nh_part *p, chip *c) {
    open(p, c);
    c->alive = c->runs = c->backs = false;
    go(c, NONE);
    c->charge = REST;
    c->type = NO_INPUT;
    quiet_lines(p);
    nh_tune(p, ELEM_GATE_CLOSED, 0);
    nh_tune(p, ELEM_LINK_CLOSED, 0);
    nh_tune(p, ELEM_FILL_VOLTS, 0);
    nh_tune(p, ELEM_RUN_VOLTS, 0);
    tune(p, ELEM_ILIM_VOLTS, &c->ilim, 0, 0);
    tune(p, ELEM_UP_VOLTS, &c->up, 0, 0);
    tune(p, ELEM_SELF_AMPS, &c->self, 0, 0);
    tune(p, ELEM_REST_AMPS, &c->rest, 0, 0);
    nh_drive(p, PIN_STAT, NH_Z);
    nh_drive(p, PIN_INT, NH_Z);
    nh_drive(p, PIN_DSEL, NH_Z);
    c->silent = NH_NEVER;
}

static void begin(nh_part *p, chip *c) {
    regmap_reset(p, &c->map, 0);
    c->alive = true;
    c->host = c->hot = c->depleted = c->off = c->over = false;
    c->latched = WD_FAULT;
    c->shown_fault = 0;
    c->limit = 0;
    c->cool = 5.1;
    c->watchdog = c->timer = 0;
    c->qon_ticks = c->off_ticks = c->ship_ticks = c->boost_ticks = c->adc_ticks = 0;
}

static void look(nh_part *p, chip *c) {
    double in = nh_volts(p, PIN_VBUS), bat = nh_volts(p, PIN_BAT), sys = nh_volts(p, PIN_SYS);
    if (in < (c->alive ? UVLO - 0.2 : UVLO) && bat < (c->alive ? BAT_UVLO - 0.2 : BAT_UVLO)) {
        if (c->alive)
            sleep(p, c);
        return;
    }
    if (!c->alive)
        begin(p, c);
    unsigned faults = 0;
    c->over = in > (c->over ? ENOUGH : TOO_MUCH);
    look_at_source(p, c, in, bat);
    look_at_cell(p, c, bat);
    look_at_warmth(p, c);

    double charged = nh_amps(p, ELEMENT_PASS), taken = nh_amps(p, ELEMENT_GATE), coil = c->busy ? c->amps : 0;
    charged = charged > 0 ? charged : 0;
    double lost = 0.04 * coil * coil + (sys > bat ? (sys - bat) * charged : 0) + (c->busy ? 0.1 : 0);
    double die = nh_ambient(p) + THETA * lost, warmest = 60 + 20 * (get(p, c, COMP) & 3);
    c->hot = die > (c->hot ? COOL : SHUTDOWN);

    bool boosts = look_at_boost(p, c, in, bat, &faults);
    if (boosts != c->backs) {
        open(p, c);
        c->backs = boosts;
        c->aim = nh_volts(p, PIN_PMID);
        if (boosts)
            close(p, c, is(p, c, MODES, SLOW) ? 500e3 : 1.5e6);
        interrupt(p, c);
    }
    bool ran = c->runs;
    c->runs = c->source == FIT && !c->over && !c->hot;
    nh_tune(p, ELEM_GATE_CLOSED,
            (c->source >= PROBED && !c->over) || (c->backs && c->boost_ticks > TICKS(30 + 1) && !c->tripped));
    nh_tune(p, ELEM_RUN_VOLTS, c->source >= PROBED || c->backs || is(p, c, MODES, CONV_START | CONV_RATE) ? 2 : 0);

    double most = input_limit(p, c, in, sys, c->source == FIT ? taken : 0);
    bool dpm = is(p, c, LIMITS, VDPM_STAT | IDPM_STAT), warm = die > warmest - 1;
    if (c->runs && !ran)
        c->input_most = most < 0.1 ? most : 0.1;
    double set =
        look_at_charge(p, c, bat, charged, c->runs && (dpm || warm || c->limit < 0.98 * c->cool ? dpm || warm : false));
    c->cool = between(c->cool + (warmest - die) * (die > warmest ? 0.02 : 0.002), 0, 5.1);
    /* What the device leaves of the input. */
    double room = charged + 0.5 * (0.97 * c->input_most - taken) * (sys > 1 ? in / sys : 1);
    double limit = set < room ? set : room;
    limit = limit < c->cool ? limit : c->cool;
    limit = set > 0 ? between(limit, 1e-3, 5.1) : 0;
    /* While the cell gives 5 V the transistor is open both ways. */
    if (c->backs)
        limit = 5.1;
    double was = c->limit;
    tune(p, ELEM_PASS_LIMIT, &c->limit, limit, 0.005);
    if ((was > 0) != (limit > 0))
        nh_tune(p, ELEM_FILL_VOLTS, limit > 0 ? 2 : 0);
    if (limit > 0)
        nh_tune(p, ELEM_PASS_VOLTS, c->backs ? 4.7 : charge_volts(p, c, is(p, c, COMP, 0xe0) ? charged : 0));
    change(p, c, BATV, THERM_STAT, c->runs && warm ? THERM_STAT : 0);

    if (c->backs) {
        double up = 4.55 + (get(p, c, BOOST) >> 4) * 0.064;
        c->aim = c->aim < up - 0.2 ? c->aim + 0.2 : up;
    } else {
        double least = 3 + (get(p, c, SYSTEM) >> 1 & 7) * 0.1, more = 0.011 * set + 0.03;
        c->aim = bat < least ? least + 0.15 : bat + 0.05;
        c->aim = bat + more > c->aim ? bat + more : c->aim;
        if (c->runs && !c->busy)
            close(p, c, 1.5e6);
        else if (!c->runs && c->busy)
            open(p, c);
    }
    tune(p, ELEM_UP_VOLTS, &c->up, in > UVLO ? (in > 5 ? 5.8 : in - 0.7) : bat, 0.05);
    tune(p, ELEM_SELF_AMPS, &c->self,
         c->source == PROBED ? BAD_AMPS
         : c->source == NONE ? 15e-6
         : c->busy           ? 3e-3
                             : 1.5e-3,
         0);
    double load = is(p, c, SYSTEM, BAT_LOAD) ? 15e-3 : 0;
    tune(p, ELEM_REST_AMPS, &c->rest, load + (c->backs ? 5e-3 : c->source != NONE ? 5e-6 : c->off ? 12e-6 : 32e-6), 0);

    measure(p, c, in, bat, sys, charged);
    watch(p, c, &faults);
    faults |= c->ntc;
    if (c->source != NONE && (c->over || c->source == POOR))
        faults |= INPUT_FAULT << 4;
    else if (c->hot)
        faults |= TOO_HOT << 4;
    else if (c->charge == FAILED)
        faults |= TIMED_OUT << 4;
    if (c->source != NONE && bat > 1.04 * charge_volts(p, c, 0))
        faults |= BAT_FAULT;
    fault(p, c, faults);
    show(p, c, bat);
}

/* ----------------------------------------------------------------- registers */

static void regmap_reading(nh_part *p, void *state, unsigned address) {
    (void)p, (void)state, (void)address;
}

static void regmap_read(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    (void)value;
    if (address != FAULT)
        return;
    c->latched = c->shown_fault & 0xf8;
    regmap_set(p, &c->map, FAULT, c->latched | (c->shown_fault & 7));
}

static void regmap_written(nh_part *p, void *state, unsigned address, uint64_t value) {
    chip *c = state;
    if (address == ID && value & REG_RST) {
        unsigned status = get(p, c, STATUS), faults = get(p, c, FAULT);
        regmap_reset(p, &c->map, c->map.pointer);
        regmap_set(p, &c->map, STATUS, status);
        regmap_set(p, &c->map, FAULT, faults);
        c->timer = 0;
        c->host = false;
        return;
    }
    if (!c->host || (address == SYSTEM && value & WD_RST))
        c->watchdog = 0;
    c->host = true;
}

/* ----------------------------------------------------------------- callbacks */

static void plan(nh_part *p, const chip *c) {
    nh_time next = c->tick < c->period ? c->tick : c->period;
    nh_wake_at(p, next < c->silent ? next : c->silent);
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
    if (nh_now(p) >= c->silent) {
        c->silent = NH_NEVER;
        nh_drive(p, PIN_INT, NH_Z);
    }
    if (nh_now(p) >= c->tick) {
        c->tick = nh_now(p) + TICK;
        look(p, c);
    }
    if (nh_now(p) >= c->period)
        convert(p, c);
    plan(p, c);
}

static bool i2c_start(nh_part *p, void *state, int port, bool read) {
    (void)port;
    return ((chip *)state)->alive && regmap_start(p, state, &((chip *)state)->map, read);
}
static bool i2c_write(nh_part *p, void *state, int port, uint8_t byte) {
    chip *c = state;
    (void)port;
    if (!c->map.addressed && byte > LAST)
        return false;
    /* These two hold on to what they have, pages 35 and 46. */
    unsigned at = c->map.pointer, modes = get(p, c, MODES), floor = get(p, c, VINDPM);
    bool data = c->map.addressed;
    bool taken = regmap_write(p, state, &c->map, byte);
    if (data && at == MODES && is(p, c, SYSTEM, OTG_CONFIG))
        change(p, c, MODES, SLOW, modes);
    if (data && at == VINDPM && !is(p, c, VINDPM, FORCE_VINDPM))
        change(p, c, VINDPM, 0x7f, floor);
    return taken;
}
static uint8_t i2c_read(nh_part *p, void *state, int port) {
    (void)port;
    return regmap_next(p, state, &((chip *)state)->map);
}
static void i2c_stop(nh_part *p, void *state, int port) {
    (void)port;
    regmap_stop(p, state, &((chip *)state)->map);
}

const nh_model bq25895 = {
    .name = "bq25895",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .i2c_start = i2c_start,
    .i2c_write = i2c_write,
    .i2c_read = i2c_read,
    .i2c_stop = i2c_stop,
};
