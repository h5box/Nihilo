/* TI DRV8323: three half-bridge gate drivers with current-controlled outputs, after
 * SLVSDJ3D (February 2017, revised March 2022). Numbers in brackets are its sections.
 * And the DRV8353, its sister for 100 V, after ZHCSIN3A (August 2018, revised June 2019): the same
 * registers with other numbers behind them, a pump above VDRAIN, a rail of its own for the low side.
 *
 * One model for the version set by resistors and the one set over SPI: the first fills the
 * registers of the second from the levels at its pins. The gates are driven by the
 * circuit elements of the package, whose currents are set here. A phase that runs by the mean of its pulses
 * takes their widths in a small form from a timer that tells them, and else from their edges.
 *
 * The buck converter of the DRV8323RS is in buck.h.
 *
 * Not in here: the temperature of the chip, and with it OTW and OTSD; the ripple of the
 * charge pump; the trim with which the chip makes the offset of its amplifiers smaller, by itself or when CAL asks for
 * it: how much is left the sheet does not tell but for the 4 mV of 7.5, which it measures with CAL high. So the offset
 * stays what the package says, and a controller learns it; its drift of 10 uV/K; that the DRV8353 waits another 100 ns
 * to 200 ns when current holds the phase up while the high side goes off (8.3.1.4.2). */
#include "model/flying/flying.h"
#include "model/ignored/ignored.h"
#include "nh_model.h"

#ifdef PIN_NSHDN
#define HAS_BUCK 1
#include "buck.h"
#else
#define HAS_BUCK 0
#endif

#ifdef PIN_NSCS
#define BY_SPI 1
#else
#define BY_SPI 0
#endif

#ifdef PIN_CAL
#define HAS_CAL 1
#else
#define HAS_CAL 0
#define PIN_CAL 0 /* never looked at */
#endif

#ifdef PIN_VGLS
#define HUNDRED 1
#else
#define HUNDRED 0
#endif

/* 7.5. Typical values, or the only one there is. */
#if HUNDRED
#define PROPAGATION (200 * NH_NS)
#define SETTLES (50 * NH_NS)
#define RESET_LEAST (5 * NH_US)
#define HOLD_SOURCE 50e-3
#define HOLD_SINK 100e-3
#define ACTIVE_AMPS 8.5e-3
#define DRAIN_AMPS 1.9e-3 /* into VDRAIN */
#define SLEEP_AMPS 20e-6
#define UVLO_FALLING 8.3
#define UVLO_RISING 8.5
#define DRAIN_FALLING 6.4
#define DRAIN_RISING 6.6
#define PUMP_MOST 10.5
#define PUMP_LEAST 5.0
#define LOW_RAIL_LEAST 4.25
#else
#define PROPAGATION (150 * NH_NS)
#define SETTLES (30 * NH_NS) /* tSET of the amplifiers for each V/V of gain: 0.15 us at 5, 1.2 us at 40 */
#define RESET_LEAST (8 * NH_US)
#define HOLD_SOURCE 10e-3
#define HOLD_SINK 50e-3
#define ACTIVE_AMPS 10.5e-3
#define SLEEP_AMPS 12e-6
#define UVLO_FALLING 5.6
#define UVLO_RISING 5.8
#define PUMP_MOST 11.0
#define PUMP_LEAST 2.8
#endif
#define WAKE_TIME NH_MS
#define SLEEP_TIME NH_MS
#define RESET_MOST (40 * NH_US)
#define PIN_DRIVE_TIME (4 * NH_US) /* of the version set by resistors */
#define STRONG_SINK 2.0
#define UVLO_DEGLITCH (10 * NH_US)
#define PUMP_STEP 0.05 /* the pump follows its supply in such steps */

/* 8.4.1.1: inputs are ignored this long after ENABLE has gone low, and nFAULT is low until
 * the drivers have shut down. */
#define IGNORED_AFTER (50 * NH_US)
#define SHUT_AFTER (400 * NH_US)

/* The levels of the gate monitors are not published: an estimate below the plateau of any
 * power transistor. */
#define GATE_IS_ON 2.0
#define GATE_IS_OFF 1.0
/* How often they are looked at while one gate waits for the other. */
#define HANDSHAKE (20 * NH_NS)
/* How often currents and supplies are looked at. An overcurrent is found up to so much
 * later than the deglitch time says. */
#define LOOK (2 * NH_US)
#define IDLE_LOOK (10 * NH_US)  /* also while all runs by its mean: that ends far below every limit */
#define TOLD_LOOK (100 * NH_US) /* and while a timer tells the widths: each period looks at the currents by itself */
#define WAKE_LOOK (50 * NH_US)
/* A transistor that is switched on and still has so much across it: its phase has not moved yet. */
#define MOVED 1.0
/* So many periods alike make a phase one whose mean says all, for as long as its transistors drop less than
 * this share of what counts as an overcurrent: the ripple comes on top. */
#define ALIKE 3
#define MEAN_SHARE 0.4
#define OUT_STEP 2e-5    /* V, at the output of an amplifier */
#define FADED 1e-3       /* V there: without pulses a current falls within microseconds */
#define MEAN_PAUSE NH_MS /* after an end for that reason */
#define SAME (2 * NH_NS)
/* Estimates: before the middle of the low side the current has to get into an amplifier, and firmware reads it then. */
#define BEFORE_LOW (2 * NH_US)
#define AFTER_LOW NH_US
/* Whoever measures three phases with fewer converters does it for so long from the middle of the low side on, and while
 * a phase runs by its edges its current goes on changing: an amplifier is looked at so often then. */
#define MEASURED_FOR (2 * NH_US)
#define FOLLOWS (200 * NH_NS)
/* The same for a phase that runs by its mean, which is looked at once in a period and just before that middle: only if
 * the current has changed since the last time by what moves the output of the amplifier by so many volts, of which that
 * look misses 1/16. */
#define FOLLOWS_MEAN (400 * NH_NS)
#define CHANGED 5e-3
#define LONGEST_PAUSE (50 * NH_MS)

enum { PHASES = 3, GATES = 6 }; /* gate 2 k is the high side of phase k, 2 k + 1 its low side */
#if HUNDRED
enum { STATUS1, STATUS2, DRIVER, GATE_HS, GATE_LS, OCP, CSA, CONFIGURATION, REGISTERS };
/* The table of register 5 tells other values after a reset (4 us, 0.6 V) than the figure above it
 * (2 us, 1 V): those of the table are here. */
static const uint16_t DEFAULTS[REGISTERS] = {[GATE_HS] = 0x3ff, [GATE_LS] = 0x7ff, [OCP] = 0x169, [CSA] = 0x283};
#else
enum { STATUS1, STATUS2, DRIVER, GATE_HS, GATE_LS, OCP, CSA, REGISTERS };

static const uint16_t DEFAULTS[REGISTERS] = {[GATE_HS] = 0x3ff, [GATE_LS] = 0x7ff, [OCP] = 0x159, [CSA] = 0x283};
#endif

/* Bits of STATUS1. The one of a transistor is 5 minus the number of its gate. */
enum { FAULT = 1 << 10, VDS_OCP = 1 << 9, GDF = 1 << 8, UVLO = 1 << 7 };
/* and of STATUS2, likewise. */
enum { SA_OC = 1 << 10, CPUV = 1 << 6 };
/* Bits of DRIVER. */
enum {
    OCP_ACT = 1 << 10, /* of the DRV8353: all three stop with one */
    DIS_CPUV = 1 << 9,
    DIS_GDF = 1 << 8,
    ONE_PWM_COM = 1 << 4,
    ONE_PWM_DIR = 1 << 3,
    COAST = 4,
    BRAKE = 2,
    CLR_FLT = 1
};
/* Bits of CSA. */
enum { CSA_FET = 1 << 10, VREF_DIV = 1 << 9, LS_REF = 1 << 8, DIS_SEN = 1 << 5 };
enum { SIX_PWM, THREE_PWM, ONE_PWM, INDEPENDENT };
enum { LATCHED, RETRY, REPORT, IGNORED }; /* OCP_MODE */

#if HUNDRED
static const double SOURCE_AMPS[16] = {0.05, 0.05, 0.1,  0.15, 0.3,  0.35, 0.4,  0.45,
                                       0.55, 0.6,  0.65, 0.7,  0.85, 0.9,  0.95, 1.0};
static const double TRIP_VOLTS[16] = {0.06, 0.07, 0.08, 0.09, 0.1, 0.2, 0.3, 0.4,
                                      0.5,  0.6,  0.7,  0.8,  0.9, 1.0, 1.5, 2.0};
#else
static const double SOURCE_AMPS[16] = {0.01, 0.03, 0.06, 0.08, 0.12, 0.14, 0.17, 0.19,
                                       0.26, 0.33, 0.37, 0.44, 0.57, 0.68, 0.82, 1.0};
static const double TRIP_VOLTS[16] = {0.06, 0.13, 0.2,  0.26, 0.31, 0.45, 0.53, 0.6,
                                      0.68, 0.75, 0.94, 1.13, 1.3,  1.5,  1.7,  1.88};
#endif

static const int INPUT[GATES] = {PIN_INHA, PIN_INLA, PIN_INHB, PIN_INLB, PIN_INHC, PIN_INLC};
static const int GATE[GATES] = {PIN_GHA, PIN_GLA, PIN_GHB, PIN_GLB, PIN_GHC, PIN_GLC};
static const int SWITCH_NODE[PHASES] = {PIN_SHA, PIN_SHB, PIN_SHC};
static const int SENSE_P[PHASES] = {PIN_SPA, PIN_SPB, PIN_SPC};
static const int SENSE_N[PHASES] = {PIN_SNA, PIN_SNB, PIN_SNC};
/* What the low side pulls its gates down to. */
#if HUNDRED
#define LOW_SOURCE(phase) SENSE_P[phase]
#else
#define LOW_SOURCE(phase) PIN_PGND
#endif
static const int UP[GATES] = {ELEM_HA_UP_AMPS, ELEM_LA_UP_AMPS, ELEM_HB_UP_AMPS,
                              ELEM_LB_UP_AMPS, ELEM_HC_UP_AMPS, ELEM_LC_UP_AMPS};
static const int DOWN[GATES] = {ELEM_HA_DOWN_AMPS, ELEM_LA_DOWN_AMPS, ELEM_HB_DOWN_AMPS,
                                ELEM_LB_DOWN_AMPS, ELEM_HC_DOWN_AMPS, ELEM_LC_DOWN_AMPS};
static const int AMPLIFIER[PHASES] = {ELEM_SO_A_VOLTS, ELEM_SO_B_VOLTS, ELEM_SO_C_VOLTS};
static const int OFFSET[PHASES] = {STIM_OFFSET_A, STIM_OFFSET_B, STIM_OFFSET_C};

typedef enum { ASLEEP, WAKING, READY, CLOSING } mode;

typedef struct gate {
    bool on;      /* what it is being driven to */
    bool driving; /* with the high current, until `since` plus tDRIVE */
    bool low;     /* it has been seen below GATE_IS_OFF */
    nh_time since, low_since;
    nh_time over_since; /* of the voltage across its transistor, or NH_NEVER */
} gate;

typedef struct change {
    nh_time at;
    uint8_t inputs;
} change;
enum { CHANGES = 8 };

/* One phase as its inputs tell of it, and as the circuit takes it, see nh_half_bridge(). */
typedef struct pulses {
    nh_time rose, fell;              /* the last edges of what is wanted of the high side */
    nh_time low_fell, gap;           /* of the low side, and what lies between the two at both edges */
    nh_time apart, low_apart;        /* the last two times it rose, the last two middles of the low side */
    nh_time low_middle, seen_middle; /* the last ones as they were seen */
    nh_time middle, period;          /* of a pulse whose halves are alike; from one to the next */
    uint8_t steady;                  /* so many periods were alike */
    bool turn;                       /* which middle the period is taken from next */
    nh_time took[2];                 /* a gate to be seen low after it was switched off, or 0 */
    nh_time next;                    /* the mean begins, or the current is looked at */
    nh_time not_before;              /* the mean is not tried again */
    bool low_on;                     /* the low side is wanted */
    bool pausing;                    /* both are off, because the mean is to begin */
    bool mean;                       /* the circuit takes the mean over a period */
    /* While the mean runs by edges: since when it counts, the integral up to `summed` of the width it stands for,
     * in ps^2, that width, and the one of the next period. */
    nh_time began, summed, shown, width;
    double given;
    double had;   /* ps for which the high side was wanted since then */
    bool high_on; /* it is */
    bool risen;   /* and has begun to be since the mean began */
    /* ps for which the high side has still to be on when it is not wanted, or off when it is: what the coil has not
     * had, or had too much, when a mean ended in the middle of a period. */
    double owes;
    nh_time paid;              /* it is right up to here */
    bool pays;                 /* the gates are the other way round because of it */
    bool late;                 /* and not all edges are those of the inputs until the next one */
    nh_time low_at, every;     /* a middle of the low side, and from one to the next */
    nh_time started;           /* the mean */
    nh_time pause;             /* after it has ended so */
    nh_time follows;           /* an amplifier follows the current until then */
    bool told;                 /* the inputs say how wide their pulses are, and have no edges */
    nh_time low_off, low_back; /* then: when the low side goes next */
    nh_half how;
    nh_half_now now;
} pulses;

typedef struct driver {
    uint8_t mode;
    nh_time until;  /* end of WAKING or CLOSING */
    nh_time low_at; /* when ENABLE went low, or NH_NEVER */
    bool ignoring;  /* the inputs, since ENABLE is low */

    uint16_t reg[REGISTERS];
    bool pumped, low_supply; /* gates off while one of the rails is low */
    uint8_t tripped;         /* phases that a fault has stopped, one bit each */
    nh_time retry_at;        /* or NH_NEVER */
    nh_time supply_low_at;   /* or NH_NEVER */
    double pump_volts;
    nh_time sense_since[PHASES];
    nh_time settled[PHASES]; /* the next look at an amplifier for what an edge has made of the current, or NH_NEVER */

    change line[CHANGES]; /* inputs on their way through the chip */
    uint8_t first, count;
    uint8_t inputs;

    gate gates[GATES];
    pulses pulses[PHASES];
    nh_pulses trains[GATES];  /* what the inputs were told of last */
    uint8_t news;             /* phases that were told since the last wake(), one bit each */
    double out_volts[PHASES]; /* told to the amplifiers */
    double gate_amps;         /* that the means take out of VM */
    nh_time look_at;
    bool fades; /* a current that no pulse holds is still seen by an amplifier */

    uint16_t in, out;
    uint8_t bits;
    bool selected;
    nh_time clock_at;

    nh_time next; /* when all but the converter is due */
#if HAS_BUCK
    converter_state buck;
#endif
    flying flying;
    ignored ignored;
} driver;

/* ----------------------------------------------------------------- registers */

static unsigned field(const driver *d, int reg, int shift, unsigned mask) {
    return d->reg[reg] >> shift & mask;
}
static unsigned pwm_mode(const driver *d) {
    return field(d, DRIVER, 5, 3);
}
static nh_time drive_time(const driver *d) {
    return BY_SPI ? 500 * NH_NS << field(d, GATE_LS, 8, 3) : PIN_DRIVE_TIME;
}
static nh_time dead_time(const driver *d) {
    return 50 * NH_NS << field(d, OCP, 8, 3);
}
static nh_time deglitch(const driver *d) {
    unsigned code = field(d, OCP, 4, 3);
    return HUNDRED ? NH_US << code : 2 * NH_US * (1 + code);
}
static nh_time retry_time(const driver *d) {
    return field(d, OCP, 10, 1) ? 50 * NH_US : (HUNDRED ? 8 : 4) * NH_MS;
}
static double source_amps(const driver *d, int g) {
    return SOURCE_AMPS[field(d, g % 2 ? GATE_LS : GATE_HS, 4, 15)];
}
static double sink_amps(const driver *d, int g) {
    return 2 * SOURCE_AMPS[field(d, g % 2 ? GATE_LS : GATE_HS, 0, 15)];
}

/* --------------------------------------------------------------------- gates */

static double gate_volts(nh_part *p, int g) {
    return nh_volts(p, GATE[g]) - nh_volts(p, g % 2 ? LOW_SOURCE(g / 2) : SWITCH_NODE[g / 2]);
}

static void push(nh_part *p, int g, double up, double down) {
    nh_tune(p, UP[g], up);
    nh_tune(p, DOWN[g], down);
}

static unsigned gain(const driver *d) {
    return 5u << field(d, CSA, 6, 3);
}

static void end_mean(nh_part *p, driver *d, int k);
static void look_at_mean(nh_part *p, driver *d, int k);

static void turn(nh_part *p, driver *d, int g, bool on, double amps) {
    gate *x = &d->gates[g];
    end_mean(p, d, g / 2);
    x->on = on;
    x->driving = true;
    x->low = false;
    x->since = nh_now(p);
    x->over_since = NH_NEVER;
    d->settled[g / 2] = nh_now(p) + gain(d) * SETTLES;
    push(p, g, on ? amps : 0, on ? 0 : amps);
}

/* Notices when a gate that is switched off has arrived. */
static bool is_low(nh_part *p, driver *d, int g) {
    gate *x = &d->gates[g];
    if (x->on)
        return false;
    if (!x->low && gate_volts(p, g) < GATE_IS_OFF) {
        x->low = true;
        x->low_since = nh_now(p);
        d->pulses[g / 2].took[g % 2] = x->low_since - x->since;
    }
    return x->low;
}

enum { ALL = 7 };

static bool halted(const driver *d, int phase) {
    return d->low_supply || d->pumped || d->tripped >> phase & 1;
}

static void show_fault(nh_part *p, driver *d) {
    unsigned other = d->reg[STATUS2] & (7u << 8 | CPUV | 0x3f);
    bool any = d->reg[STATUS1] & (VDS_OCP | GDF | UVLO) || other;
    d->reg[STATUS1] = (uint16_t)(any ? d->reg[STATUS1] | FAULT : d->reg[STATUS1] & ~FAULT);
    bool low = d->mode == WAKING || (d->mode == CLOSING && nh_now(p) < d->low_at + SHUT_AFTER) || d->tripped ||
               d->low_supply || d->pumped ||
               (d->mode == READY && (d->reg[STATUS1] & (VDS_OCP | GDF) || d->reg[STATUS2] & 7u << 8));
    nh_drive(p, PIN_NFAULT, low ? NH_LOW : NH_HIGH);
}

/* A gate that is switched off for a fault goes gently: 8.3.6.3.1. With how much the DRV8323 does not
 * tell; it takes here the current that holds a gate low. 8.3.6.6 of the DRV8353 tells it. */
static double gentle_amps(const driver *d, int g) {
#if HUNDRED
    unsigned code = field(d, g % 2 ? GATE_LS : GATE_HS, 0, 15);
    return 2 * SOURCE_AMPS[code < 8 ? 0 : code - 7];
#else
    (void)d, (void)g;
    return HOLD_SINK;
#endif
}

static void open_phases(nh_part *p, driver *d, unsigned phases) {
    for (int g = 0; g < GATES; g++) {
        if (!(phases >> g / 2 & 1))
            continue;
        turn(p, d, g, false, gentle_amps(d, g));
        d->gates[g].driving = false;
    }
}

/* Off until the fault is cleared. */
static void trip(nh_part *p, driver *d, unsigned phases) {
    open_phases(p, d, phases);
    d->tripped |= (uint8_t)phases;
}

static void clear_faults(nh_part *p, driver *d) {
    d->reg[STATUS1] = 0;
    d->reg[STATUS2] = 0;
    d->tripped = 0;
    d->retry_at = NH_NEVER;
    show_fault(p, d);
}

static const char *transistor(int g) {
    static const char *const names[GATES] = {"high A", "low A", "high B", "low B", "high C", "low C"};
    return names[g];
}

static void gate_fault(nh_part *p, driver *d, int g, double volts) {
    if (d->reg[DRIVER] & DIS_GDF)
        return;
    nh_note(p, "gate drive fault: the gate of transistor %s is at %.1f V, %.1f us after it was switched %s",
            transistor(g), volts, (double)drive_time(d) / NH_US, d->gates[g].on ? "on" : "off");
    d->reg[STATUS1] |= GDF;
    d->reg[STATUS2] |= (uint16_t)(1u << (5 - g));
    trip(p, d, ALL);
    show_fault(p, d);
}

/* The end of tDRIVE. */
static void settle(nh_part *p, driver *d, int g) {
    gate *x = &d->gates[g];
    double volts = gate_volts(p, g);
    x->driving = false;
    push(p, g, x->on ? HOLD_SOURCE : 0, x->on ? 0 : HOLD_SINK);
    if (x->on ? volts < GATE_IS_ON : volts > GATE_IS_OFF)
        gate_fault(p, d, g, volts);
}

/* What the inputs ask of the six gates, one bit each: 8.3.1.1. */
static unsigned commutation(const driver *d, unsigned in) {
    /* INLA INHB INLB, turned round for the other direction; which phase is switched and which
     * one is held low. Table 8-4. */
    static const struct {
        int8_t pwm, low;
    } STEP[8] = {{-1, -1}, {2, 1}, {1, 0}, {2, 0}, {0, 2}, {0, 1}, {1, 2}, {0, 3}};
    unsigned state = (in >> 1 & 1) << 2 | (in >> 2 & 1) << 1 | (in >> 3 & 1);
    bool back = in >> 4 & 1 || d->reg[DRIVER] & ONE_PWM_DIR;
    if (back && state != 0 && state != 7)
        state ^= 7;
    if (!(in >> 5 & 1) || d->reg[DRIVER] & BRAKE)
        return 0x2a;
    if (state == 0)
        return 0;
    unsigned out = STEP[state].low == 3 ? 2u << 2 | 2u << 4 : 2u << 2 * STEP[state].low;
    unsigned pwm = in & 1 ? 1 : d->reg[DRIVER] & ONE_PWM_COM ? 0 : 2;
    return out | pwm << 2 * STEP[state].pwm;
}

static unsigned wanted(const driver *d) {
    unsigned in = d->inputs, out = 0, how = pwm_mode(d);
    if (d->reg[DRIVER] & COAST)
        return 0;
    if (how == ONE_PWM)
        return commutation(d, in);
    if (how == INDEPENDENT)
        return in;
    for (int k = 0; k < PHASES; k++) {
        unsigned high = in >> 2 * k & 1, low = in >> (2 * k + 1) & 1;
        if (how == THREE_PWM)
            out |= (low ? high ? 1u : 2u : 0) << 2 * k;
        else if (high != low)
            out |= (high ? 1u : 2u) << 2 * k;
    }
    return out;
}

static nh_time later(nh_time a, nh_time b) {
    return a > b ? a : b;
}

static nh_time sooner(nh_time a, nh_time b) {
    return a < b ? a : b;
}

/* Moves one gate towards what is wanted. Returns when to look again. */
/* The same with what a phase has to make up for. Around the middle of the low side firmware measures the current, for
 * which the low side has to be on. Sets when that changes. */
static unsigned driven(driver *d, nh_time now, nh_time *next) {
    unsigned want = wanted(d);
    for (int k = 0; k < PHASES; k++) {
        pulses *u = &d->pulses[k];
        u->pays = false;
        if (u->owes == 0)
            continue;
        unsigned own = want >> 2 * k & 3, other = u->owes > 0 ? 2 : 1;
        nh_time into = (now + 4 * u->every + BEFORE_LOW - u->low_at) % u->every;
        bool measured = into < BEFORE_LOW + AFTER_LOW;
        *next = sooner(*next, now + (measured ? BEFORE_LOW + AFTER_LOW : u->every) - into);
        if (own != other || measured)
            continue;
        want ^= 3u << 2 * k;
        u->pays = u->late = true;
        *next = sooner(*next, now + (nh_time)(u->owes > 0 ? u->owes : -u->owes) + 1);
    }
    return want;
}

static nh_time advance(nh_part *p, driver *d, int g, bool want) {
    gate *x = &d->gates[g], *other = &d->gates[g ^ 1];
    nh_time now = nh_now(p), next = NH_NEVER;
    if (x->driving && now >= x->since + drive_time(d))
        settle(p, d, g);
    if (halted(d, g / 2))
        return NH_NEVER;
    if (x->on && !want)
        turn(p, d, g, false, sink_amps(d, g));
    if (!x->on && want) {
        bool alone = pwm_mode(d) == INDEPENDENT && !d->pulses[g / 2].late;
        if (alone || (is_low(p, d, g ^ 1) && now >= other->low_since + dead_time(d))) {
            turn(p, d, g, true, source_amps(d, g));
            if (!alone) { /* what couples into the other gate while the phase moves is taken away */
                other->driving = true;
                other->since = now;
                push(p, g ^ 1, 0, STRONG_SINK);
                next = sooner(next, now + drive_time(d));
            }
        } else {
            next = other->low ? other->low_since + dead_time(d) : now + HANDSHAKE;
        }
    }
    if (x->driving)
        next = sooner(next, x->since + drive_time(d));
    return next;
}

/* -------------------------------------------------------------- what it watches */

static void overcurrent(nh_part *p, driver *d, int phase) {
    unsigned how = field(d, OCP, 6, 3);
    if (how != REPORT) {
        trip(p, d, !HUNDRED || d->reg[DRIVER] & OCP_ACT ? ALL : 1u << phase);
        d->retry_at = how == RETRY ? nh_now(p) + retry_time(d) : NH_NEVER;
    }
    show_fault(p, d);
}

/* A voltage that has been too high for the deglitch time. */
static bool lasts(nh_part *p, const driver *d, nh_time *since, bool over) {
    if (!over) {
        *since = NH_NEVER;
        return false;
    }
    if (*since == NH_NEVER)
        *since = nh_now(p);
    return nh_now(p) >= *since + deglitch(d);
}

static double trip_volts(const driver *d) {
    return TRIP_VOLTS[field(d, OCP, 0, 15)];
}

static double drop(nh_part *p, const driver *d, int g) {
    int k = g / 2;
    double node = nh_volts(p, SWITCH_NODE[k]);
    if (g % 2 == 0)
        return nh_volts(p, PIN_VDRAIN) - node;
    return node - nh_volts(p, d->reg[CSA] & (LS_REF | CSA_FET) ? SENSE_N[k] : SENSE_P[k]);
}

static void watch_transistors(nh_part *p, driver *d) {
    if (field(d, OCP, 6, 3) == IGNORED)
        return;
    for (int g = 0; g < GATES; g++) {
        if (halted(d, g / 2))
            continue;
        gate *x = &d->gates[g];
        double volts = x->on ? drop(p, d, g) : 0;
        if (!lasts(p, d, &x->over_since, volts > trip_volts(d)))
            continue;
        if (!(d->reg[STATUS1] & 1u << (5 - g)))
            nh_note(p, "overcurrent: %.3f V across transistor %s, the limit is %.3f V", volts, transistor(g),
                    trip_volts(d));
        d->reg[STATUS1] |= (uint16_t)(VDS_OCP | 1u << (5 - g));
        overcurrent(p, d, g / 2);
    }
}

static void watch_shunts(nh_part *p, driver *d) {
    double most = 0.25 * (1 + field(d, CSA, 0, 3));
    if (field(d, OCP, 6, 3) == IGNORED || d->reg[CSA] & DIS_SEN)
        return;
    for (int k = 0; k < PHASES; k++) {
        if (halted(d, k))
            continue;
        double volts = nh_volts(p, SENSE_P[k]);
        if (!lasts(p, d, &d->sense_since[k], volts > most))
            continue;
        if (!(d->reg[STATUS2] & SA_OC >> k))
            nh_note(p, "overcurrent: %.2f V at SP%c, the limit is %.2f V", volts, 'A' + k, most);
        d->reg[STATUS2] |= (uint16_t)(SA_OC >> k);
        overcurrent(p, d, k);
    }
}

/* SO falls when current flows from SP to SN: figure 8-27. Returns what is at the input times the gain, 0 where the mean
 * of the pulses tells it. */
static double amplify_one(nh_part *p, driver *d, int k) {
    double reference = nh_volts(p, PIN_VREF);
    bool all = HAS_CAL && nh_level(p, PIN_CAL), any = all || field(d, CSA, 2, 7);
    bool own = all || field(d, CSA, 4 - k, 1);
    /* 8.3.4.3: whoever calibrates one finds all of them about half of VREF, and that one with a gain of 40. */
    double middle = d->reg[CSA] & VREF_DIV || (any && !HUNDRED) ? reference / 2 : reference - 0.3;
    double times = own && !HUNDRED ? 40 : gain(d);
    bool across = d->reg[CSA] & CSA_FET;
    const pulses *u = &d->pulses[k];
    double in = own || (across && !d->gates[2 * k + 1].on)
                    ? 0
                    : nh_volts(p, across ? SWITCH_NODE[k] : SENSE_P[k]) - nh_volts(p, SENSE_N[k]);
    if (u->mean && !own)
        in = !u->low_on ? 0 : u->now.source + (across ? u->now.drop[1] : 0);
    in *= times;
    double out = middle - in - times * nh_stimulus(p, OFFSET[k]);
    out = out < 0 ? 0 : out > reference ? reference : out;
    /* Nobody sees less, and what the supply does by microvolts would have it settle anew each time. */
    double change = out - d->out_volts[k];
    if (change >= OUT_STEP || change <= -OUT_STEP) {
        d->out_volts[k] = out;
        nh_tune(p, AMPLIFIER[k], out);
    }
    return u->mean ? 0 : in;
}

static void amplify(nh_part *p, driver *d) {
    d->fades = false;
    for (int k = 0; k < PHASES; k++) {
        double in = amplify_one(p, d, k);
        d->fades |= in > FADED || in < -FADED;
    }
}

/* When an amplifier is looked at next while the low side is on, for whoever measures around the middle of it. */
static nh_time around_the_middle(const driver *d, int k, nh_time now) {
    const pulses *u = &d->pulses[k];
    if (!d->gates[2 * k + 1].on || u->period <= MEASURED_FOR)
        return NH_NEVER;
    nh_time middle = u->middle + u->period / 2;
    if (now < middle)
        return middle;
    nh_time into = (now - middle) % u->period;
    return now + (into < MEASURED_FOR ? FOLLOWS : u->period - into);
}

/* A pulse may be shorter than LOOK, and whoever samples in it finds what is there: an amplifier is looked at once more
 * when it has settled after an edge. While the phase has still to go where the edge sends it, or the other transistor
 * is about to be switched on, that is later. */
static nh_time after_edge(nh_part *p, driver *d, int k) {
    nh_time now = nh_now(p);
    pulses *u = &d->pulses[k];
    bool due = now >= d->settled[k];
    if (u->mean && due)
        look_at_mean(p, d, k);
    if (u->mean) {
        if (due)
            amplify_one(p, d, k);
        if (now >= u->follows)
            d->settled[k] = NH_NEVER;
        else if (due || d->settled[k] == NH_NEVER)
            d->settled[k] = now + FOLLOWS_MEAN;
        return d->settled[k];
    }
    if (d->settled[k] > now)
        return d->settled[k];
    bool on_its_way = !halted(d, k) && !d->gates[2 * k].on && !d->gates[2 * k + 1].on && wanted(d) >> 2 * k & 3;
    for (int g = 2 * k; g < 2 * k + 2; g++) {
        const gate *x = &d->gates[g];
        on_its_way |= x->driving && (x->on ? drop(p, d, g) > MOVED : !x->low && gate_volts(p, g) > GATE_IS_OFF);
    }
    if (!on_its_way)
        amplify_one(p, d, k);
    return d->settled[k] = on_its_way ? now + gain(d) * SETTLES : around_the_middle(d, k, now);
}

/* The pump gives 11 V above VM (10.5 V above VDRAIN), or twice VM less 1.5 V above ground: 8.3.1.3 and,
 * for the DRV8353, the table of 7.5, which says 0.1 V to 0.5 V less with a load. */
static void set_pump(nh_part *p, driver *d) {
    double volts = nh_volts(p, PIN_VM) - 1.5, change;
    volts = volts < 0 || !d->flying.good ? 0 : volts > PUMP_MOST ? PUMP_MOST : volts;
    change = volts - d->pump_volts;
    if (change < PUMP_STEP && change > -PUMP_STEP)
        return;
    d->pump_volts = volts;
    nh_tune(p, ELEM_PUMP_VOLTS, volts);
}

static void set_supplies(nh_part *p, driver *d, bool on) {
    d->pump_volts = 0;
    nh_tune(p, ELEM_PUMP_VOLTS, 0);
    if (on)
        flying_begin(p, &d->flying, ELEM_LIFT_VOLTS);
    else
        flying_end(p, &d->flying, ELEM_LIFT_VOLTS);
    for (int k = 0; k < PHASES && !on; k++)
        nh_tune(p, AMPLIFIER[k], d->out_volts[k] = 0);
    nh_tune(p, ELEM_ON_VOLTS, on ? 5 : 0);
    d->gate_amps = 0;
    nh_load(p, PIN_VM, on ? ACTIVE_AMPS : SLEEP_AMPS);
#if HUNDRED
    nh_tune(p, ELEM_DRAIN_TAKES_AMPS, on ? DRAIN_AMPS : 0);
#endif
}

static void watch_supplies(nh_part *p, driver *d) {
    double volts = nh_volts(p, PIN_VM);
    bool low = volts<UVLO_FALLING, back = volts> UVLO_RISING;
#if HUNDRED
    double drain = nh_volts(p, PIN_VDRAIN), above = nh_volts(p, PIN_VCP) - drain, rail = nh_volts(p, PIN_VGLS);
    low = low || drain < DRAIN_FALLING;
    back = back && drain > DRAIN_RISING;
#else
    double drain = volts, above = nh_volts(p, PIN_VCP) - volts;
#endif
    if (!low)
        d->supply_low_at = NH_NEVER;
    else if (d->supply_low_at == NH_NEVER)
        d->supply_low_at = nh_now(p);
    if (!d->low_supply && d->supply_low_at != NH_NEVER && nh_now(p) >= d->supply_low_at + UVLO_DEGLITCH) {
        nh_note(p, "supply of %.1f V, transistors at %.1f V: the gates are off below %.1f V", volts, drain,
                UVLO_FALLING);
        for (int r = DRIVER; r < REGISTERS && BY_SPI && !HUNDRED; r++) /* 8.5.1.1 */
            d->reg[r] = DEFAULTS[r];
        d->low_supply = true;
        d->reg[STATUS1] |= UVLO;
        open_phases(p, d, ALL);
    } else if (d->low_supply && back) {
        d->low_supply = false;
    }
    bool weak = above < PUMP_LEAST;
#if HUNDRED
    weak = weak || rail < LOW_RAIL_LEAST;
#else
    double rail = 11; /* nobody watches it */
#endif
    weak = weak && !(d->reg[DRIVER] & DIS_CPUV);
    if (weak && !d->pumped) {
        nh_note(p, "%.1f V for the high side and %.1f V for the low side: too little, the gates are off", above, rail);
        d->reg[STATUS2] |= CPUV;
        open_phases(p, d, ALL);
    }
    d->pumped = weak;
    show_fault(p, d);
}

/* ------------------------------------------------------------------ operation */

#if !BY_SPI
/* Which of `n` levels a pin is at. They are set by a resistor to AGND or DVDD. */
static unsigned step_of(nh_part *p, int pin, const double *shares, unsigned n) {
    double all = nh_volts(p, PIN_DVDD), share = all > 1 ? nh_volts(p, pin) / all : 0;
    unsigned i = 0;
    while (i + 1 < n && share > (shares[i] + shares[i + 1]) / 2)
        i++;
    return i;
}

static void read_pins(nh_part *p, driver *d) {
    /* 7.5, inputs of four and of seven levels: typical volts of 3.3 V. */
    static const double FOUR[] = {0, 1.2 / 3.3, 2 / 3.3, 1},
                        SEVEN[] = {0, 0.5 / 3.3, 1.1 / 3.3, 0.5, 2.2 / 3.3, 2.8 / 3.3, 1};
    static const uint8_t DRIVE[] = {0, 1, 2, 4, 8, 12, 15}, TRIP[] = {0, 1, 3, 7, 11, 15, 15};
    unsigned drive = DRIVE[step_of(p, PIN_IDRIVE, SEVEN, 7)], trip = step_of(p, PIN_VDS, SEVEN, 7);
    d->reg[DRIVER] = (uint16_t)(step_of(p, PIN_MODE, FOUR, 4) << 5);
    d->reg[GATE_HS] = d->reg[GATE_LS] = (uint16_t)(drive << 4 | drive);
    d->reg[OCP] = (uint16_t)(1 << 8 | (trip == 6 ? IGNORED : RETRY) << 6 | 1 << 4 | TRIP[trip]);
    d->reg[CSA] = (uint16_t)(VREF_DIV | step_of(p, PIN_GAIN, FOUR, 4) << 6 | 3);
}
#endif

static uint8_t read_inputs(nh_part *p) {
    uint8_t in = 0;
    for (int g = 0; g < GATES; g++)
        in |= (uint8_t)(nh_level(p, INPUT[g]) << g);
    return in;
}

static void enter(nh_part *p, driver *d, mode next, nh_time time) {
    d->mode = (uint8_t)next;
    d->until = time == NH_NEVER ? NH_NEVER : nh_now(p) + time;
    if (next == WAKING) {
        for (int r = 0; r < REGISTERS; r++)
            d->reg[r] = DEFAULTS[r];
        d->low_supply = d->pumped = false;
        d->tripped = 0;
        d->retry_at = d->supply_low_at = NH_NEVER;
        set_supplies(p, d, true);
    }
    if (next == ASLEEP)
        set_supplies(p, d, false);
    show_fault(p, d);
}

static void get_ready(nh_part *p, driver *d) {
#if !BY_SPI
    read_pins(p, d);
#endif
    for (int g = 0; g < GATES; g++) {
        turn(p, d, g, false, HOLD_SINK);
        d->gates[g].driving = false;
    }
    for (int k = 0; k < PHASES; k++) {
        d->sense_since[k] = NH_NEVER;
        d->pulses[k] = (pulses){.next = NH_NEVER};
    }
    d->inputs = read_inputs(p);
    d->count = 0;
    enter(p, d, READY, NH_NEVER);
}

/* ENABLE has been low for longer than a pulse that resets faults. */
static void close(nh_part *p, driver *d) {
    unsigned want = wanted(d);
    for (int k = 0; k < PHASES; k++) {
        if (!d->pulses[k].mean)
            continue;
        /* Nobody would end it later: the pulses that are missed are counted only while the chip is awake. */
        end_mean(p, d, k);
        for (int g = 2 * k; g < 2 * k + 2; g++)
            d->gates[g].on = want >> g & 1;
    }
    for (int g = 0; g < GATES; g++) {
        if (d->gates[g].on)
            nh_fault(p,
                     "ENABLE has been low for 50 us and transistor %s is still on: its gate floats now and turns off "
                     "slowly. "
                     "Take all inputs low within 40 us of ENABLE",
                     transistor(g));
        d->gates[g].on = d->gates[g].driving = false;
        push(p, g, 0, 0);
    }
    enter(p, d, CLOSING, SLEEP_TIME - IGNORED_AFTER);
}

/* Whether the circuit tells when a supply has gone half the way to where the chip would act. */
static bool is_called(nh_part *p, const driver *d) {
    double vm = nh_volts(p, PIN_VM), spare = vm - UVLO_FALLING;
#if HUNDRED
    double drain = nh_volts(p, PIN_VDRAIN), rail = nh_volts(p, PIN_VGLS) - LOW_RAIL_LEAST;
    if (!nh_call_when(p, PIN_VDRAIN, (drain - DRAIN_FALLING) / 2) || !nh_call_when(p, PIN_VGLS, rail / 2))
        return false;
#else
    double drain = vm;
#endif
    double pump = nh_volts(p, PIN_VCP) - drain - PUMP_LEAST;
    /* The drain and the pump move against each other. */
    return !d->low_supply && !d->pumped && nh_call_when(p, PIN_VM, (spare < pump ? spare : pump) / 4) &&
           nh_call_when(p, PIN_VCP, pump / 4);
}

static void look(nh_part *p, driver *d) {
    bool busy = false;
    for (int g = 0; g < GATES; g++)
        busy |= d->gates[g].on || (d->pulses[g / 2].mean && !d->pulses[g / 2].told);
    set_pump(p, d);
    watch_supplies(p, d);
    for (int k = 0; k < PHASES; k++)
        if (d->pulses[k].mean)
            look_at_mean(p, d, k);
    watch_transistors(p, d);
    watch_shunts(p, d);
    amplify(p, d);
    bool told = d->pulses[0].told && d->pulses[1].told && d->pulses[2].told;
    d->look_at = nh_now(p) + (busy || d->fades ? LOOK : told && is_called(p, d) ? TOLD_LOOK : IDLE_LOOK);
    /* A short circuit shows at the output, long before that. */
    for (int k = 0; k < PHASES; k++)
        if (d->pulses[k].told && !nh_call_when(p, SWITCH_NODE[k], MEAN_SHARE * trip_volts(d)))
            d->look_at = sooner(d->look_at, nh_now(p) + LOOK);
}

/* ------------------------------------------------------------------- the mean */

static double amps_of_vm(const driver *d) {
    return ACTIVE_AMPS + d->gate_amps;
}

/* What the gates take with every pulse comes out of VM, through the pump or the low rail. */
static void feed_gates(nh_part *p, driver *d) {
    double amps = 0;
    for (int k = 0; k < PHASES; k++) {
        const pulses *u = &d->pulses[k];
        if (u->mean)
            amps += (u->now.coulombs[0] + u->now.coulombs[1]) * u->how.hertz;
    }
    double off = amps - d->gate_amps;
    if (amps > 0 && off < 1e-4 && off > -1e-4)
        return;
    d->gate_amps = amps;
    nh_load(p, PIN_VM, amps_of_vm(d));
}

/* From now on every edge counts again. Both gates are low, as they are in between. */
static void end_mean(nh_part *p, driver *d, int k) {
    pulses *u = &d->pulses[k];
    if (u->pausing)
        u->next = NH_NEVER;
    u->pausing = false;
    if (!u->mean)
        return;
    u->mean = false;
    u->steady = 0;
    u->next = NH_NEVER;
    if (u->told) { /* from the next period on there are edges again */
        u->told = false;
        /* What still flows does so without pulses, and the amplifiers have to follow it. */
        d->look_at = sooner(d->look_at, nh_now(p) + LOOK);
        nh_pulses_again(p, INPUT[2 * k]);
        nh_pulses_again(p, INPUT[2 * k + 1]);
    }
    nh_half_bridge(p, GATE[2 * k], GATE[2 * k + 1], &(nh_half){0});
    for (int g = 2 * k; g < 2 * k + 2; g++) {
        gate *x = &d->gates[g];
        x->on = x->driving = false;
        x->low = true;
        x->low_since = 0;
        push(p, g, 0, HOLD_SINK);
    }
    feed_gates(p, d);
}

/* For how long both gates are low at one edge: that of the inputs, or longer while one waits for the other. */
static nh_time gap(const driver *d, int k, int off) {
    const pulses *u = &d->pulses[k];
    nh_time waits = pwm_mode(d) == INDEPENDENT ? 0 : u->took[off] + dead_time(d);
    return u->gap > waits ? u->gap : waits;
}

/* Tells the circuit of pulses of this width. It begins only if the circuit takes the mean. */
static bool tell(nh_part *p, driver *d, int k, nh_time width) {
    pulses *u = &d->pulses[k];
    nh_time late = gap(d, k, 1) - u->gap, both = gap(d, k, 1) + gap(d, k, 0);
    if (width <= late || width - late + both >= u->period)
        return false;
    double period = (double)u->period;
    nh_half how = {.hertz = 1e12 / period, .on = {(double)(width - late) / period}};
    how.on[1] = 1 - how.on[0] - (double)both / period;
    double vm = nh_volts(p, PIN_VM) - 1;
    how.volts[0] = nh_volts(p, PIN_VCP) - nh_volts(p, PIN_VDRAIN);
#if HUNDRED
    (void)vm;
    how.volts[1] = nh_volts(p, PIN_VGLS);
#else
    how.volts[1] = vm < 11 ? vm : 11;
#endif
    for (int side = 0; side < 2; side++) {
        double off = how.volts[side] - u->how.volts[side];
        if (u->mean && off < PUMP_STEP && off > -PUMP_STEP)
            how.volts[side] = u->how.volts[side];
        how.up_amps[side] = source_amps(d, 2 * k + side);
        how.down_amps[side] = sink_amps(d, 2 * k + side);
    }
    if (!nh_half_bridge(p, GATE[2 * k], GATE[2 * k + 1], &how))
        return false;
    u->how = how;
    return true;
}

/* Whether a transistor or a shunt comes near what the chip would act upon. */
static bool is_near_a_limit(const driver *d, const pulses *u) {
    double trip = MEAN_SHARE * trip_volts(d), most = MEAN_SHARE * 0.25 * (1 + field(d, CSA, 0, 3));
    if (field(d, OCP, 6, 3) == IGNORED)
        return false;
    return u->now.drop[0] > trip || u->now.drop[1] > trip || (!(d->reg[CSA] & DIS_SEN) && u->now.source > most);
}

static void sum_up(pulses *u, nh_time now) {
    u->given += (double)u->shown * (double)(now - u->summed);
    u->had += u->high_on ? (double)(now - u->summed) : 0;
    u->summed = now;
}

/* From the middle of the low side on, or from where the mean begins. */
static void count_anew(pulses *u, nh_time now, nh_time width) {
    u->began = u->summed = now;
    u->given = u->had = 0;
    u->risen = false;
    u->shown = width;
}

static nh_time look_before_low(const pulses *u) {
    return u->middle + u->period / 2 - u->period / 100;
}

/* An edge says how wide the pulse of this period is when part of the period is over, and the width before stood for
 * that part. The rest of the period makes up for it: in the middle of the low side the coil has had its volts for as
 * long as from the pulse itself. */
static bool tell_late(nh_part *p, driver *d, int k, nh_time width) {
    pulses *u = &d->pulses[k];
    nh_time now = nh_now(p), end = look_before_low(u), late = width;
    sum_up(u, now);
    double owed = (double)width * (double)(now - u->began) - u->given;
    if (owed != 0 && end > now) {
        double all = (double)width + owed / (double)(end - now);
        late = all > 0 ? (nh_time)all : 0;
    }
    u->shown = late;
    return tell(p, d, k, late);
}

/* The mean ends while the pulses go on. Until now it held the width before, and has given another share of this period
 * than the pulses would have; it may be more than any width of the rest makes up for. The edges do, as soon as they
 * can: left out, it was up to 2 V over a period. */
static void break_off(nh_part *p, driver *d, int k) {
    pulses *u = &d->pulses[k];
    nh_time now = nh_now(p);
    sum_up(u, now);
    double late = (double)(gap(d, k, 1) - u->gap);
    double given = (u->given - late * (double)(now - u->began)) / (double)u->period;
    double owes = u->had - (u->risen ? late : 0) - given;
    end_mean(p, d, k);
    if (owes < SAME && owes > -SAME)
        return;
    u->owes = owes;
    u->paid = now;
    /* Widths that jump about are not worth a mean. */
    u->pause = u->pause && now - u->started < 10 * u->pause ? 2 * u->pause : MEAN_PAUSE;
    u->pause = u->pause < LONGEST_PAUSE ? u->pause : LONGEST_PAUSE;
    u->not_before = now + u->pause;
}

/* What has been made up for since the last time. */
static void pay(driver *d, int k, nh_time now) {
    pulses *u = &d->pulses[k];
    double dt = (double)(now - u->paid);
    u->paid = now;
    if (halted(d, k) || (!(wanted(d) >> 2 * k & 3) && now > later(u->fell, u->low_fell) + u->period))
        u->owes = 0;
    if (u->pays)
        u->owes = u->owes > dt ? u->owes - dt : u->owes < -dt ? u->owes + dt : 0;
}

static void look_at_mean(nh_part *p, driver *d, int k) {
    pulses *u = &d->pulses[k];
    bool still = nh_half_bridge(p, GATE[2 * k], GATE[2 * k + 1], &u->how);
    if (still)
        nh_half_bridge_now(p, GATE[2 * k], &u->now);
    if (still && !is_near_a_limit(d, u))
        return;
    u->not_before = nh_now(p) + MEAN_PAUSE;
    /* Nothing is made up for: a gate that is held against its input would hide a short circuit from the chip. */
    end_mean(p, d, k);
}

/* In the middle of a pulse the current is its mean. The transistors have to be off before the circuit takes
 * the mean, so both are switched off there, and it begins when their gates are low. */
static void begin_mean(nh_part *p, driver *d, int k) {
    pulses *u = &d->pulses[k];
    int high = 2 * k, low = high + 1;
    if (!u->pausing) {
        /* Asks at first, with what changes nothing, whether anybody could take a mean. */
        if (d->low_at != NH_NEVER || halted(d, k) || !d->gates[high].on || d->gates[low].on ||
            !nh_half_bridge(p, GATE[high], GATE[low], &(nh_half){0}))
            return;
        turn(p, d, high, false, sink_amps(d, high));
        u->pausing = true;
    }
    if (!is_low(p, d, high) || !is_low(p, d, low)) {
        u->next = nh_now(p) + HANDSHAKE;
        return;
    }
    u->pausing = false;
    if (!tell(p, d, k, 2 * (u->middle - u->rose))) {
        u->not_before = nh_now(p) + MEAN_PAUSE;
        return;
    }
    u->mean = true;
    u->started = nh_now(p);
    u->low_at = u->middle + u->period / 2;
    u->every = u->period;
    count_anew(u, nh_now(p), 2 * (u->middle - u->rose));
    for (int g = high; g <= low; g++) {
        d->gates[g].on = d->gates[g].driving = false;
        push(p, g, 0, HOLD_SINK);
    }
    look_at_mean(p, d, k);
    feed_gates(p, d);
    /* A timer that says how wide its pulses are may do so now. */
    if (u->mean && (pwm_mode(d) == SIX_PWM || pwm_mode(d) == INDEPENDENT)) {
        nh_pulses_again(p, INPUT[high]);
        nh_pulses_again(p, INPUT[low]);
    }
}

static bool is_alike(nh_time a, nh_time b) {
    return (a < b ? b - a : a - b) <= SAME;
}

/* The middle of a pulse of an input as it gets to the gates. */
static nh_time middle_of(const nh_pulses *t, nh_time period) {
    return t->start + PROPAGATION + (t->around ? 0 : period / 2);
}

/* The inputs of a phase have said what their pulses are like: as follow() finds it from edges, but at once for a whole
 * period. */
static void hear(nh_part *p, driver *d, int k) {
    pulses *u = &d->pulses[k];
    const nh_pulses *high = &d->trains[2 * k], *low = high + 1;
    nh_time now = nh_now(p);
    if (!u->mean)
        return;
    u->told = true;
    if (!(high->hertz > 0) ||
        !is_alike((nh_time)(1e12 / high->hertz), low->hertz > 0 ? (nh_time)(1e12 / low->hertz) : 0)) {
        end_mean(p, d, k);
        return;
    }
    nh_time period = (nh_time)(1e12 / high->hertz + 0.5);
    nh_time width = (nh_time)(high->duty * (double)period + 0.5), rest = (nh_time)(low->duty * (double)period + 0.5);
    nh_time middle = middle_of(high, period), other = middle_of(low, period);
    nh_time apart = (middle < other ? other - middle : middle - other) % period;
    if (width + rest > period || !is_alike(apart, period / 2)) {
        end_mean(p, d, k);
        return;
    }
    if (now > middle + period / 2)
        middle += (now - middle + period / 2) / period * period;
    u->period = period;
    u->gap = (period - width - rest) / 2;
    u->middle = middle;
    if (!tell(p, d, k, width)) {
        end_mean(p, d, k);
        return;
    }
    u->low_off = middle - width / 2 - u->gap;
    u->low_back = middle + width / 2 + u->gap;
    u->low_on = now < u->low_off || now >= u->low_back;
    u->low_off += now >= u->low_off ? period : 0;
    u->low_back += now >= u->low_back ? period : 0;
    u->next = middle + period / 2 - period / 100;
    u->next += now >= u->next ? period : 0;
}

/* What the edges of a phase do whose pulses are only told of. True if something has changed. */
static bool goes_on(driver *d, int k, nh_time now) {
    pulses *u = &d->pulses[k];
    bool was = u->low_on;
    if (!u->told)
        return false;
    if (now >= u->low_off) {
        u->low_on = false;
        u->low_off += u->period;
    }
    if (now >= u->low_back) {
        u->low_on = true;
        u->low_back += u->period;
    }
    return u->low_on != was;
}

/* Follows what is wanted of a phase: bit 0 of the high side, bit 1 of the low side. A timer takes new
 * widths in the middle of the low side, in that of the high side or at an edge, and what keeps its
 * place tells which. So each edge tells the half of a pulse that it ends. */
static void follow(nh_part *p, driver *d, int k, unsigned was, unsigned want) {
    pulses *u = &d->pulses[k];
    nh_time now = nh_now(p), width;
    if (u->mean) {
        sum_up(u, now);
        u->low_at = u->middle + u->period / 2;
        u->every = u->period;
    }
    u->risen |= want & ~was & 1;
    u->high_on = want & 1;
    u->low_on = want & 2;
    if (u->owes == 0)
        u->late = false;
    if (was & ~want & 2)
        u->low_fell = now;
    if (want & ~was & 1) {
        nh_time low = u->fell + (now - u->fell) / 2, before = u->fell - u->rose;
        u->apart = now - u->rose;
        u->low_apart = low - u->low_middle;
        u->low_middle = low;
        u->rose = now;
        u->gap = u->low_fell > u->fell ? now - u->low_fell : 0;
        u->middle += u->period;
        if (is_alike(u->low_apart, u->period))
            u->middle = low + u->period / 2;
        else if (is_alike(u->apart, u->period))
            u->middle = now + before / 2;
        if (u->steady < ALIKE)
            return;
        width = u->middle > now ? 2 * (u->middle - now) : 0;
        if (u->mean && !tell_late(p, d, k, width))
            break_off(p, d, k);
        else if (!u->mean && u->owes == 0 && now >= u->not_before && u->took[0] && u->took[1])
            u->next = now + width / 2;
    }
    if (was & ~want & 1) {
        width = now - u->rose;
        nh_time middle = u->rose + width / 2, apart = middle - u->seen_middle;
        nh_time off = middle > u->middle ? middle - u->middle : u->middle - middle;
        bool centred = is_alike(apart, u->period), low = is_alike(u->low_apart, u->period);
        bool edge = !centred && !low && is_alike(u->apart, u->period), alike = centred || low || edge;
        u->seen_middle = middle;
        u->fell = now;
        if (centred || edge)
            u->middle = middle;
        else if (u->middle < now && off < u->period / 32)
            width = 2 * (now - u->middle);
        else
            alike = false;
        if (!alike) {
            if (u->mean)
                break_off(p, d, k);
            /* Whichever of the two it is that keeps its place. */
            u->period = u->turn ? apart : u->low_apart;
            u->turn = !u->turn;
            u->middle = middle;
        }
        u->steady = alike ? (uint8_t)(u->steady + (u->steady < ALIKE)) : 0;
        if (u->mean && !tell_late(p, d, k, now - u->rose))
            break_off(p, d, k);
        /* What the ripple adds is zero in the middle of the low side; it is looked at just before. */
        if (u->mean) {
            u->next = look_before_low(u);
            /* From the next period on. In this one a width that came in the middle of the pulse has done half. */
            u->width = width;
        }
    }
}

/* When a phase has rested for longer than between any two of its pulses, or NH_NEVER while a side is on. Until then
 * the mean would hold a node that the current has moved to the other rail. */
static nh_time pulses_over(const driver *d, int k) {
    const pulses *u = &d->pulses[k];
    bool low_last = u->low_fell > u->fell, low_runs = u->low_fell + 2 * u->period > u->fell;
    if (wanted(d) >> 2 * k & 3 || !low_runs)
        return NH_NEVER;
    return (low_last ? u->low_fell : u->fell) + u->gap + SAME;
}

/* When it is plain without an edge that the mean gives something else than the pulse, or NH_NEVER: the high side has
 * been on for so long behind the middle that the two halves are not alike, see follow(), or it is off for so long that
 * even a pulse that began now would be less than what the mean has given since the middle of the low side. */
static nh_time ends_by(const pulses *u) {
    if (!u->mean || u->told)
        return NH_NEVER;
    if (u->high_on)
        return u->middle > u->rose ? 2 * u->middle - u->rose + u->period / 16 : NH_NEVER;
    nh_time next = u->middle + u->period; /* `middle` is that of the last pulse until this one begins */
    if (u->risen || next <= u->began)
        return NH_NEVER;
    return u->began + 2 * u->period * (next - u->began) / (2 * u->period + u->shown) + SAME;
}

static nh_time run_gates(nh_part *p, driver *d) {
    nh_time now = nh_now(p), next = d->look_at;
    bool news = false;
    for (int k = 0; k < PHASES; k++)
        if (d->pulses[k].owes != 0)
            pay(d, k, now);
    while (d->count && d->line[d->first].at <= now) {
        unsigned was = wanted(d);
        d->inputs = d->line[d->first].inputs;
        d->first = (uint8_t)((d->first + 1) % CHANGES);
        d->count--;
        unsigned want = wanted(d);
        for (int k = 0; k < PHASES; k++)
            if (!d->pulses[k].told && (was ^ want) >> 2 * k & 3)
                follow(p, d, k, was >> 2 * k & 3, want >> 2 * k & 3), news |= d->pulses[k].mean;
    }
    for (int k = 0; k < PHASES; k++) {
        pulses *u = &d->pulses[k];
        if (d->news >> k & 1)
            hear(p, d, k), news = true;
        news |= goes_on(d, k, now);
        nh_time over = u->mean && !u->told ? pulses_over(d, k) : NH_NEVER;
        if (now >= over) {
            end_mean(p, d, k); /* no more pulses */
            over = NH_NEVER;
        } else if (u->mean && now > u->middle + 2 * u->period) {
            u->told ? end_mean(p, d, k) : break_off(p, d, k); /* one side stays on */
        }
        if (now >= ends_by(u))
            break_off(p, d, k);
        next = sooner(next, sooner(over, ends_by(u)));
        if (u->next <= now) {
            u->next = u->told ? u->next + u->period : NH_NEVER;
            u->middle += u->told ? u->period : 0;
            if (u->mean && !u->told) {
                if (u->shown != u->width && !tell(p, d, k, u->width))
                    end_mean(p, d, k);
                count_anew(u, now, u->width);
            }
            if (u->mean) {
                double was = u->now.source;
                look_at_mean(p, d, k);
                double change = (u->now.source - was) * gain(d);
                if (change > CHANGED || change < -CHANGED)
                    u->follows = now + u->period / 100 + MEASURED_FOR;
            } else {
                begin_mean(p, d, k);
            }
            news = true;
        }
        next = sooner(next, u->next);
        if (u->told)
            next = sooner(next, sooner(u->low_off, u->low_back));
    }
    d->news = 0;
    if (news)
        amplify(p, d);
    if (d->retry_at <= now)
        clear_faults(p, d);
    unsigned want = driven(d, now, &next);
    /* First whatever goes off. */
    for (int off = 1; off >= 0; off--)
        for (int g = 0; g < GATES; g++)
            if (!d->pulses[g / 2].mean && !d->pulses[g / 2].pausing && (want >> g & 1) != (unsigned)off)
                next = sooner(next, advance(p, d, g, !off));
    if (d->count)
        next = sooner(next, d->line[d->first].at);
    for (int k = 0; k < PHASES; k++)
        next = sooner(next, after_edge(p, d, k));
    next = sooner(next, d->look_at); /* it may have become sooner */
    return sooner(next, d->retry_at);
}

/* Until something is due, in the driver or in the converter beside it. */
static void rest(nh_part *p, driver *d) {
    nh_time next = d->next;
#if HAS_BUCK
    next = sooner(next, buck_go_on(p, &d->buck));
#endif
    nh_wake_at(p, next);
}

static nh_time ignores(nh_part *p, driver *d) {
    static const char *const WHY[] = {0, "ENABLE is low", "COAST is set", "a gate drive fault is latched",
                                      "an overcurrent is latched"};
    bool stuck = d->mode == READY && d->tripped && d->retry_at == NH_NEVER;
    unsigned why = !nh_level(p, PIN_ENABLE)                     ? 1
                   : d->mode == READY && d->reg[DRIVER] & COAST ? 2
                   : stuck && d->reg[STATUS1] & GDF             ? 3
                   : stuck                                      ? 4
                                                                : 0;
    return ignored_ask(p, &d->ignored, why && read_inputs(p) != 0, why, WHY);
}

static void go_on(nh_part *p, driver *d) {
    nh_time now = nh_now(p), next = d->until;
    if (d->mode == WAKING && now >= d->until)
        get_ready(p, d);
    else if (d->mode == CLOSING && now >= d->until)
        enter(p, d, ASLEEP, NH_NEVER);
    if (d->mode == READY && d->low_at != NH_NEVER && now >= d->low_at + IGNORED_AFTER)
        close(p, d);
    if (d->mode == WAKING) {
        next = sooner(d->until, flying_look(p, &d->flying, ELEM_LIFT_VOLTS, PIN_CPL, "CPH and CPL"));
        set_pump(p, d);
        next = sooner(next, now + WAKE_LOOK);
    } else if (d->mode == READY) {
        bool called = now < d->next && (d->pulses[0].told || d->pulses[1].told || d->pulses[2].told);
        if (now >= d->look_at || called)
            look(p, d);
        next = run_gates(p, d);
        if (d->low_at != NH_NEVER)
            next = sooner(next, d->low_at + IGNORED_AFTER);
    } else if (d->mode == CLOSING) {
        show_fault(p, d);
        /* VREF may go away meanwhile, and no output stands above it. */
        amplify(p, d);
        next = sooner(now < d->low_at + SHUT_AFTER ? d->low_at + SHUT_AFTER : d->until, now + IDLE_LOOK);
    } else {
        next = d->until;
    }
    d->next = sooner(next, ignores(p, d));
    rest(p, d);
}

static void enable(nh_part *p, driver *d, bool high) {
    if (!high) {
        d->low_at = nh_now(p);
        /* Which gates are on when it lets go of them, only the edges tell. */
        for (int k = 0; k < PHASES; k++)
            end_mean(p, d, k);
        return;
    }
    nh_time low = d->low_at == NH_NEVER ? 0 : nh_now(p) - d->low_at;
    d->low_at = NH_NEVER;
    if (d->mode == ASLEEP || d->mode == CLOSING)
        enter(p, d, WAKING, WAKE_TIME);
    else if (d->mode == READY && low >= RESET_LEAST && low <= RESET_MOST)
        clear_faults(p, d);
}

/* ------------------------------------------------------------------------ SPI */

#if BY_SPI
enum { WRITABLE = (1 << REGISTERS) - 1 - (1 << STATUS1 | 1 << STATUS2) };

static void write_register(nh_part *p, driver *d, unsigned address, uint16_t data) {
    if (address >= REGISTERS || !(WRITABLE >> address & 1)) {
        nh_fault(p, "write to register %u, which is read-only or reserved", address);
        return;
    }
    if (field(d, GATE_HS, 8, 7) == 6) { /* locked */
        if (address == GATE_HS && data >> 8 == 3)
            d->reg[GATE_HS] = (uint16_t)((d->reg[GATE_HS] & 0xff) | 3 << 8);
        if (address != DRIVER)
            return;
        data = (uint16_t)((d->reg[DRIVER] & ~7) | (data & 7));
    }
    if (address == GATE_HS && data >> 8 != 3 && data >> 8 != 6)
        data = (uint16_t)((data & 0xff) | (d->reg[GATE_HS] & 0x700));
    bool high = d->inputs;
    for (int k = 0; k < PHASES && address == DRIVER; k++) {
        high |= d->pulses[k].told;
        if (d->pulses[k].told) /* whatever it says now, the edges tell what comes of it */
            end_mean(p, d, k);
    }
    if (address == DRIVER && ((data ^ d->reg[DRIVER]) & 3 << 5) && high)
        nh_fault(p, "PWM_MODE changed while inputs are high: take all INHx and INLx low before");
    d->reg[address] = data;
    if (address == DRIVER && data & CLR_FLT) {
        d->reg[DRIVER] &= (uint16_t)~CLR_FLT;
        clear_faults(p, d);
    }
}

static void select_chip(nh_part *p, driver *d, bool high) {
    if (high && d->selected && d->bits != 16) {
        nh_fault(p, "SPI word of %u bits: they are 16 bits long, this one is ignored", d->bits);
    } else if (high && d->selected && !(d->in & 0x8000)) {
        write_register(p, d, d->in >> 11 & 15, d->in & 0x7ff);
    }
    d->selected = !high;
    d->bits = 0;
    d->in = d->out = 0;
    d->clock_at = 0;
    nh_drive(p, PIN_SDO, NH_Z);
    if (!high && nh_level(p, PIN_SCLK))
        nh_fault(p, "SCLK is high when nSCS falls: the clock rests low (SPI mode 1)");
}

static bool give(driver *d) {
    if (d->bits == 5) {
        unsigned address = d->in & 15;
        d->out = address < REGISTERS ? d->reg[address] : 0;
    }
    return d->bits >= 5 && d->bits < 16 && d->out >> (15 - d->bits) & 1;
}

static void take(driver *d, bool bit) {
    if (d->bits < 16)
        d->in = (uint16_t)(d->in << 1 | bit);
    if (d->bits < 255)
        d->bits++;
}

/* Data goes out with the rising edge and is taken in with the falling one: 8.5.1.1. */
static void clock(nh_part *p, driver *d, bool high) {
    if (!d->selected)
        return;
    if (high) {
        if (d->clock_at && nh_now(p) - d->clock_at < 95 * NH_NS)
            nh_fault(p, "SCLK period of %.0f ns, at least 100 ns are needed",
                     (double)(nh_now(p) - d->clock_at) / NH_NS);
        d->clock_at = nh_now(p);
        nh_drive(p, PIN_SDO, give(d) ? NH_Z : NH_LOW); /* it only pulls down */
        return;
    }
    take(d, nh_level(p, PIN_SDI));
}

/* The bits of a transfer that comes as a message, one by one. */
static uint32_t spi(nh_part *p, void *state, int port, uint32_t in, int bits) {
    driver *d = state;
    (void)p, (void)port;
    if (!d->selected)
        return 1;
    if (bits)
        take(d, in);
    return give(d);
}
#endif

/* ------------------------------------------------------------------ callbacks */

static void power(nh_part *p, void *state, bool on) {
    driver *d = state;
    static const int PULLED[] = {
        PIN_INHA, PIN_INLA, PIN_INHB, PIN_INLB, PIN_INHC, PIN_INLC, PIN_ENABLE,
#if HAS_CAL
        PIN_CAL,
#endif
    };
#if HAS_BUCK
    buck_off(p, &d->buck);
#endif
    if (!on)
        return;
    for (unsigned i = 0; i < sizeof PULLED / sizeof *PULLED; i++)
        nh_pull(p, PULLED[i], NH_LOW);
#if BY_SPI
    nh_pull(p, PIN_NSCS, NH_LOW);
    nh_pull(p, PIN_SCLK, NH_LOW);
    nh_pull(p, PIN_SDI, NH_LOW);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPHA});
#endif
    d->low_at = nh_now(p);
    d->retry_at = d->supply_low_at = NH_NEVER;
    for (int k = 0; k < PHASES; k++)
        d->settled[k] = NH_NEVER;
    enter(p, d, ASLEEP, NH_NEVER);
    d->next = NH_NEVER;
    rest(p, d);
}

static void wake(nh_part *p, void *state) {
    driver *d = state;
    if (HAS_BUCK && nh_now(p) < d->next)
        rest(p, d);
    else
        go_on(p, d);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    driver *d = state;
#if BY_SPI
    if (d->mode == READY && pin == PIN_NSCS)
        select_chip(p, d, high);
    if (d->mode == READY && pin == PIN_SCLK)
        clock(p, d, high);
    if (pin == PIN_SCLK || pin == PIN_SDI || (pin == PIN_NSCS && !high))
        return;
#endif
    if (pin == PIN_ENABLE)
        enable(p, d, high);
    for (int g = 0; g < GATES && d->mode == READY; g++) {
        if (pin != INPUT[g])
            continue;
        nh_time at = nh_now(p) + PROPAGATION;
        change *last = &d->line[(d->first + d->count + CHANGES - 1) % CHANGES];
        if (!d->count || (last->at != at && d->count < CHANGES)) {
            last = &d->line[(d->first + d->count) % CHANGES];
            d->count++;
        }
        *last = (change){at, read_inputs(p)};
        if (BY_SPI && d->retry_at != NH_NEVER && field(d, GATE_LS, 10, 1))
            clear_faults(p, d); /* CBC */
    }
    go_on(p, d);
}

/* Edges are wanted until a phase runs by its mean. */
static bool pwm(nh_part *p, void *state, int pin, const nh_pulses *pulses) {
    driver *d = state;
    int g = 0;
    while (g < GATES && pin != INPUT[g])
        g++;
    if (g == GATES || !d->pulses[g / 2].mean || (pwm_mode(d) != SIX_PWM && pwm_mode(d) != INDEPENDENT))
        return false;
    d->trains[g] = *pulses;
    d->news |= (uint8_t)(1u << g / 2);
    d->next = nh_now(p);
    rest(p, d);
    return true;
}

const nh_model drv8323 = {
    .name = "drv8323",
    .state_size = sizeof(driver),
    .power = power,
    .wake = wake,
    .edge = edge,
    .pwm = pwm,
    .pwm_if_small = true,
#if BY_SPI
    .spi = spi,
#endif
};
