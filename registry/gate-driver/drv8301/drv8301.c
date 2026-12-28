/* TI DRV8301: three half-bridge gate drivers with bootstrap supplies and two shunt amplifiers, after
 * SLOS719F (August 2011, revised January 2016). Numbers in brackets are its sections.
 * And the DRV8302, after ZHCS138C (revised March 2016): the same without SPI. Its pins fill in the
 * registers here that it does not have.
 *
 * The gates are driven by the circuit elements of the package, whose currents are set here.
 *
 * The buck converter of both is in buck.h.
 *
 * Not in here: the temperature of the
 * chip, and with it OTW and OTSD; ripple of the pump; the drift of the offset of the amplifiers, 10 uV/K. */
#include "buck.h"
#include "model/flying/flying.h"
#include "model/ignored/ignored.h"
#include "nh_model.h"

#ifdef PIN_NSCS
#define BY_SPI 1
#else
#define BY_SPI 0
#endif

/* 6.5, 6.9. Typical values, or the only one there is. */
#define PROPAGATION (45 * NH_NS)
#define START (5 * NH_MS)
#define SUPPLY_FALLING 5.9
#define SUPPLY_RISING 6.0
#define GATE_SUPPLY_LEAST 8.0
#define GATE_SUPPLY_MOST 16.0
#define STANDBY_AMPS 20e-6
#define IDLE_AMPS 5e-3
#define PULSE (64 * NH_US)
#define RESPONSE (1500 * NH_NS)
#define PUMP_VOLTS 11.0 /* 9.5 V to 11.5 V are left of it with a load */
/* 100 nC six times in 100 us make 6 mA of gate current, and the supply gives 10 mA more than at rest. */
#define PUMP_TAKES (10.0 / 6)

/* [7.4.1] */
#define QUICK (10 * NH_US)
#define FULL (20 * NH_US)
/* [8.1.1] */
#define NODE_MOST 8.5
/* [6.6] */
#define OUTPUT_LEAST 0.3
#define OUTPUT_MOST 5.7
/* The DRV8302 takes OC_ADJ at DVDD as "no protection"; where that begins it does not say. 2.4 V is the
 * highest limit of 6.5. */
#define ADJUST_OFF 2.6

/* The level of the hand shake is not published: an estimate below the plateau of any power transistor. */
#define GATE_IS_OFF 1.0
#define HANDSHAKE (10 * NH_NS)
/* How often currents and supplies are looked at. */
#define LOOK (2 * NH_US)
#define IDLE_LOOK (10 * NH_US)

enum { PHASES = 3, GATES = 6, ALL = 7 }; /* gate 2 k is the high side of phase k, 2 k + 1 its low side */
enum { STATUS1, STATUS2, CONTROL1, CONTROL2, REGISTERS };
/* Bits of STATUS1. The one of a transistor is 5 minus the number of its gate. */
enum { FAULT = 1 << 10, GVDD_UV = 1 << 9, PVDD_UV = 1 << 8, OVERCURRENT = 0x3f };
enum { GVDD_OV = 1 << 7 };                                /* of STATUS2 */
enum { GATE_RESET = 1 << 2, THREE_PWM = 1 << 3 };         /* of CONTROL1 */
enum { CAL1 = 1 << 4, CAL2 = 1 << 5, OFF_TIME = 1 << 6 }; /* of CONTROL2 */
enum { LIMIT, LATCH, REPORT, IGNORE };                    /* OCP_MODE */

static const double SOURCE_AMPS[4] = {1.7, 0.7, 0.25, 0.25}, SINK_AMPS[4] = {2.3, 1.0, 0.5, 0.5};
static const double TRIP_VOLTS[32] = {0.060, 0.068, 0.076, 0.086, 0.097, 0.109, 0.123, 0.138, 0.155, 0.175, 0.197,
                                      0.222, 0.250, 0.282, 0.317, 0.358, 0.403, 0.454, 0.511, 0.576, 0.648, 0.730,
                                      0.822, 0.926, 1.043, 1.175, 1.324, 1.491, 1.679, 1.892, 2.131, 2.400};

static const int INPUT[GATES] = {PIN_INH_A, PIN_INL_A, PIN_INH_B, PIN_INL_B, PIN_INH_C, PIN_INL_C};
static const int GATE[GATES] = {PIN_GH_A, PIN_GL_A, PIN_GH_B, PIN_GL_B, PIN_GH_C, PIN_GL_C};
static const int SOURCE[GATES] = {PIN_SH_A, PIN_SL_A, PIN_SH_B, PIN_SL_B, PIN_SH_C, PIN_SL_C};
static const int UP[GATES] = {ELEM_HA_UP_AMPS, ELEM_LA_UP_AMPS, ELEM_HB_UP_AMPS,
                              ELEM_LB_UP_AMPS, ELEM_HC_UP_AMPS, ELEM_LC_UP_AMPS};
static const int DOWN[GATES] = {ELEM_HA_DOWN_AMPS, ELEM_LA_DOWN_AMPS, ELEM_HB_DOWN_AMPS,
                                ELEM_LB_DOWN_AMPS, ELEM_HC_DOWN_AMPS, ELEM_LC_DOWN_AMPS};
static const int REST[GATES] = {ELEM_HA_REST_CLOSED, ELEM_LA_REST_CLOSED, ELEM_HB_REST_CLOSED,
                                ELEM_LB_REST_CLOSED, ELEM_HC_REST_CLOSED, ELEM_LC_REST_CLOSED};
static const char *const NAME[GATES] = {"high A", "low A", "high B", "low B", "high C", "low C"};

typedef enum { ASLEEP, STARTING, READY } mode;

typedef struct gate {
    bool on;
    bool resting; /* weakly low: the phase is stopped */
    bool low;     /* it has been seen below GATE_IS_OFF */
    bool limited; /* off for an overcurrent, until its input has been away or `limited_to` */
    nh_time low_since;
    nh_time over_since; /* of the voltage across its transistor, or NH_NEVER */
    nh_time limited_to;
} gate;

typedef struct change {
    nh_time at;
    uint8_t inputs;
} change;
enum { CHANGES = 8 };

typedef struct driver {
    uint8_t mode;
    nh_time until;  /* end of STARTING */
    nh_time low_at; /* when EN_GATE went low, or NH_NEVER */
    nh_time dead_time;

    uint16_t reg[REGISTERS];
    bool low_supply, low_rail; /* gates off while they are */
    bool high_rail;            /* until the next full start */
    uint8_t latched;           /* phases, one bit each */
    nh_time warned_to;         /* nOCTW is low until then */
    double pump_volts;
    flying flying;

    change line[CHANGES]; /* inputs on their way through the chip */
    uint8_t first, count;
    uint8_t inputs;

    gate gates[GATES];
    nh_time look_at;

    uint16_t in, out, reply;
    uint8_t bits;
    bool selected;
    nh_time clock_at;

    buck buck;
    nh_time next; /* when all but the buck converter is due */
    ignored ignored;
} driver;

static nh_time sooner(nh_time a, nh_time b) {
    return a < b ? a : b;
}
static unsigned strength(const driver *d) {
    return d->reg[CONTROL1] & 3;
}
static unsigned protection(const driver *d) {
    return d->reg[CONTROL1] >> 4 & 3;
}

/* --------------------------------------------------------------------- gates */

static double gate_volts(nh_part *p, int g) {
    return nh_volts(p, GATE[g]) - nh_volts(p, SOURCE[g]);
}

/* How a gate is held: by a resistor, or with a current up or down. */
static void hold(nh_part *p, driver *d, int g, bool resting, bool on) {
    gate *x = &d->gates[g];
    x->on = on && !resting;
    x->resting = resting;
    x->low = false;
    x->over_since = NH_NEVER;
    nh_tune(p, UP[g], x->on ? SOURCE_AMPS[strength(d)] : 0);
    nh_tune(p, DOWN[g], !x->on && !resting ? SINK_AMPS[strength(d)] : 0);
    nh_tune(p, REST[g], resting ? 1 : 0);
}

static bool is_low(nh_part *p, gate *x, int g) {
    if (x->on)
        return false;
    if (!x->low && gate_volts(p, g) < GATE_IS_OFF) {
        x->low = true;
        x->low_since = nh_now(p);
    }
    return x->low;
}

static bool halted(const driver *d, int phase) {
    return d->mode != READY || d->low_at != NH_NEVER || d->low_supply || d->low_rail || d->high_rail ||
           d->latched >> phase & 1;
}

/* Table 1 and table 2. */
static unsigned wanted(const driver *d) {
    unsigned out = 0;
    for (int k = 0; k < PHASES; k++) {
        bool high = d->inputs >> 2 * k & 1, low = d->inputs >> (2 * k + 1) & 1;
        if (d->reg[CONTROL1] & THREE_PWM)
            out |= (high ? 1u : 2u) << 2 * k;
        else if (high != low)
            out |= (high ? 1u : 2u) << 2 * k;
    }
    return out;
}

/* Moves one gate towards what is wanted. Returns when to look again. */
static nh_time advance(nh_part *p, driver *d, int g, bool want) {
    gate *x = &d->gates[g], *other = &d->gates[g ^ 1];
    nh_time now = nh_now(p);
    if (halted(d, g / 2)) {
        if (!x->resting)
            hold(p, d, g, true, false);
        return NH_NEVER;
    }
    if (x->limited && (!want || now >= x->limited_to))
        x->limited = false;
    want = want && !x->limited;
    if (x->resting || (x->on && !want))
        hold(p, d, g, false, false);
    if (!x->on && want) {
        if (!is_low(p, other, g ^ 1))
            return now + HANDSHAKE;
        if (now < other->low_since + d->dead_time)
            return other->low_since + d->dead_time;
        hold(p, d, g, false, true);
    }
    return x->limited ? x->limited_to : NH_NEVER;
}

/* -------------------------------------------------------------------- faults */

static void show(nh_part *p, driver *d) {
    bool fault = d->latched || d->low_supply || d->low_rail || d->high_rail;
    d->reg[STATUS1] = (uint16_t)((d->reg[STATUS1] & ~FAULT) | (fault ? FAULT : 0));
    nh_drive(p, PIN_NFAULT, fault || d->mode == STARTING ? NH_LOW : NH_HIGH);
    nh_drive(p, PIN_NOCTW, nh_now(p) < d->warned_to ? NH_LOW : NH_HIGH);
}

/* By a short pulse at EN_GATE or over SPI. An overvoltage of GVDD stays: 7.4.1. */
static void clear_faults(nh_part *p, driver *d) {
    d->latched = 0;
    d->reg[STATUS1] = 0;
    for (int g = 0; g < GATES; g++)
        d->gates[g].limited = false;
    show(p, d);
}

static void overcurrent(nh_part *p, driver *d, int g, double volts, double most) {
    unsigned how = protection(d);
    uint16_t bit = (uint16_t)(1u << (5 - g));
    if (!(d->reg[STATUS1] & bit))
        nh_note(p, "overcurrent: %.2f V across transistor %s, the limit is %.2f V", volts, NAME[g], most);
    d->reg[STATUS1] |= bit;
    if ((d->reg[CONTROL2] & 3) != 1)
        d->warned_to = nh_now(p) + PULSE;
    if (how == LATCH)
        d->latched |= (uint8_t)(1u << g / 2);
    if (how == LIMIT) {
        d->gates[g].limited = true;
        d->gates[g].limited_to = NH_NEVER;
        /* 7.3.4.1: with one more, the time begins again for all of them. */
        for (int i = 0; i < GATES && d->reg[CONTROL2] & OFF_TIME; i++)
            d->gates[i].limited_to = nh_now(p) + PULSE;
    }
    show(p, d);
}

static double trip_volts(nh_part *p, const driver *d) {
#if BY_SPI
    (void)p;
    return TRIP_VOLTS[d->reg[CONTROL1] >> 6 & 31];
#else
    (void)d;
    return nh_volts(p, PIN_OC_ADJ);
#endif
}

/* Returns when a voltage that is too high now will have lasted long enough. */
static nh_time watch_transistors(nh_part *p, driver *d) {
    double most = trip_volts(p, d);
    nh_time next = NH_NEVER, now = nh_now(p);
    if (protection(d) == IGNORE)
        return NH_NEVER;
    for (int g = 0; g < GATES; g++) {
        gate *x = &d->gates[g];
        double volts = nh_volts(p, g % 2 ? SOURCE[g - 1] : PIN_PVDD1) - nh_volts(p, SOURCE[g]);
        if (!x->on || volts <= most) {
            x->over_since = NH_NEVER;
            continue;
        }
        if (x->over_since == NH_NEVER)
            x->over_since = now;
        if (now >= x->over_since + RESPONSE) {
            overcurrent(p, d, g, volts, most);
            x->over_since = NH_NEVER;
        } else {
            next = sooner(next, x->over_since + RESPONSE);
        }
    }
    return next;
}

/* [7.3.2] */
static void amplify(nh_part *p, const driver *d) {
    static const int OUT[2] = {ELEM_SO_1_VOLTS, ELEM_SO_2_VOLTS}, P[2] = {PIN_SP1, PIN_SP2}, N[2] = {PIN_SN1, PIN_SN2};
    double middle = nh_volts(p, PIN_REF) / 2, most = nh_volts(p, PIN_AVDD) - (6.5 - OUTPUT_MOST);
    int gain = 10 << (d->reg[CONTROL2] >> 2 & 3);
    for (int i = 0; i < 2; i++) {
        bool shorted = nh_level(p, PIN_DC_CAL) || d->reg[CONTROL2] & CAL1 << i;
        double in =
            (shorted ? 0 : nh_volts(p, N[i]) - nh_volts(p, P[i])) + nh_stimulus(p, i ? STIM_OFFSET_2 : STIM_OFFSET_1);
        double out = middle - gain * in;
        nh_tune(p, OUT[i], out > most ? most : out < OUTPUT_LEAST ? OUTPUT_LEAST : out);
    }
}

/* ------------------------------------------------------------------ supplies */

/* Twice PVDD1 less 1.5 V, an estimate that leaves the 8.8 V of 6.5 at 6 V and 15 mA. */
static void run_pump(nh_part *p, driver *d) {
    double volts = 0, change;
    if (d->mode != ASLEEP && !d->high_rail && !d->low_supply && d->flying.good)
        volts = 2 * nh_volts(p, PIN_PVDD1) - 1.5;
    volts = volts < 0 ? 0 : volts > PUMP_VOLTS ? PUMP_VOLTS : volts;
    change = volts - d->pump_volts;
    if (change > 0.05 || change < -0.05 || (volts == 0 && d->pump_volts > 0)) {
        d->pump_volts = volts;
        nh_tune(p, ELEM_PUMP_VOLTS, volts);
    }
    double gates = -nh_amps(p, ELEMENT_PUMP);
    nh_load(p, PIN_PVDD1, d->mode == ASLEEP ? STANDBY_AMPS : IDLE_AMPS + (gates > 0 ? PUMP_TAKES * gates : 0));
}

static void defaults(driver *d) {
    for (int r = 0; r < REGISTERS; r++)
        d->reg[r] = 0;
}

static void watch_supplies(nh_part *p, driver *d) {
    double volts = nh_volts(p, PIN_PVDD1), rail = nh_volts(p, PIN_GVDD);
    if (d->mode == STARTING) {
        if (volts < SUPPLY_RISING) /* the time counts from when the supply is there */
            d->until = nh_now(p) + START;
        return;
    }
    if (!d->low_supply && volts < SUPPLY_FALLING) {
        nh_note(p, "PVDD1 is at %.1f V: the gates are off below %.1f V", volts, SUPPLY_FALLING);
        defaults(d); /* [7.3.4.2] */
        d->low_supply = true;
        d->reg[STATUS1] |= PVDD_UV;
    } else if (d->low_supply && volts > SUPPLY_RISING) {
        d->low_supply = false;
    }
    bool low = rail < GATE_SUPPLY_LEAST;
    if (low && !d->low_rail && !d->low_supply) {
        nh_note(p, "GVDD is at %.1f V: the gates are off below %.1f V", rail, GATE_SUPPLY_LEAST);
        d->reg[STATUS1] |= GVDD_UV;
    }
    d->low_rail = low;
    if (rail > GATE_SUPPLY_MOST && !d->high_rail) {
        nh_note(p, "GVDD is at %.1f V, above %.1f V: gates and pump are off until EN_GATE has been low for 20 us", rail,
                GATE_SUPPLY_MOST);
        d->reg[STATUS2] |= GVDD_OV;
        d->high_rail = true;
    }
    show(p, d);
}

/* ----------------------------------------------------------------- operation */

static void read_pins(nh_part *p, driver *d) {
    double share = nh_volts(p, PIN_DTC); /* of 1 V behind 100 kohm: the resistor to ground */
    double kohm = share < 0.99 ? 100 * share / (1 - share) : 1e4;
    if (kohm > 160) {
        nh_fault(p, "DTC sees %.0f kohm to ground: 0 to 150 are allowed", kohm);
        kohm = 150;
    }
    d->dead_time = 50 * NH_NS + (nh_time)(kohm * 3 * NH_NS);
#if !BY_SPI
    unsigned how = nh_volts(p, PIN_OC_ADJ) > ADJUST_OFF ? IGNORE : nh_level(p, PIN_M_OC) ? LATCH : LIMIT;
    d->reg[CONTROL1] = (uint16_t)(how << 4 | (nh_level(p, PIN_M_PWM) ? THREE_PWM : 0));
    d->reg[CONTROL2] = nh_level(p, PIN_GAIN) ? 2 << 2 : 0;
#endif
}

static uint8_t read_inputs(nh_part *p) {
    uint8_t in = 0;
    for (int g = 0; g < GATES; g++)
        in |= (uint8_t)(nh_level(p, INPUT[g]) << g);
    return in;
}

static void start(nh_part *p, driver *d) {
    defaults(d);
    d->mode = STARTING;
    d->until = nh_now(p) + START;
    d->latched = 0;
    d->low_supply = d->low_rail = d->high_rail = false;
    d->warned_to = 0;
    d->reply = 0;
    nh_tune(p, ELEM_ON_VOLTS, 5);
    flying_begin(p, &d->flying, ELEM_LIFT_VOLTS);
    for (int g = 0; g < GATES; g += 2)
        if (nh_volts(p, SOURCE[g]) > NODE_MOST)
            nh_fault(p,
                     "%.1f V at SH_%c while EN_GATE goes high: above 8.5 V the driver may not start. Raise EN_GATE "
                     "before the motor supply, or hold the node low",
                     nh_volts(p, SOURCE[g]), 'A' + g / 2);
    show(p, d);
}

static void stop(nh_part *p, driver *d) {
    defaults(d);
    d->mode = ASLEEP;
    d->latched = 0;
    d->high_rail = d->low_rail = d->low_supply = false;
    d->warned_to = 0;
    d->selected = false;
    nh_tune(p, ELEM_ON_VOLTS, 0);
    flying_end(p, &d->flying, ELEM_LIFT_VOLTS);
    nh_tune(p, ELEM_SO_1_VOLTS, 0);
    nh_tune(p, ELEM_SO_2_VOLTS, 0);
    run_pump(p, d);
    show(p, d);
}

static void get_ready(nh_part *p, driver *d) {
    d->mode = READY;
    d->count = 0;
    d->inputs = read_inputs(p);
    read_pins(p, d);
}

static nh_time ignores(nh_part *p, driver *d) {
    static const char *const WHY[] = {0, "EN_GATE is low", "GVDD was too high, until EN_GATE has been low",
                                      "an overcurrent is latched, until EN_GATE has been low"};
    unsigned why = !nh_level(p, PIN_EN_GATE) ? 1 : d->high_rail ? 2 : d->latched ? 3 : 0;
    return ignored_ask(p, &d->ignored, read_inputs(p) != 0, why, WHY);
}

static void go_on(nh_part *p, driver *d) {
    nh_time now = nh_now(p), next = NH_NEVER;
    if (d->mode != ASLEEP && d->low_at != NH_NEVER) {
        if (now >= d->low_at + FULL)
            stop(p, d);
        else
            next = d->low_at + FULL;
    }
    if (d->mode != ASLEEP && d->flying.at != FLYING_DONE) {
        next = sooner(next, flying_look(p, &d->flying, ELEM_LIFT_VOLTS, PIN_CP2, "CP1 and CP2"));
        if (d->flying.good)
            d->look_at = now;
    }
    if (d->mode == STARTING && now >= d->until)
        get_ready(p, d);
    while (d->count && d->line[d->first].at <= now) {
        d->inputs = d->line[d->first].inputs;
        d->first = (uint8_t)((d->first + 1) % CHANGES);
        d->count--;
    }
    if (d->mode != ASLEEP && now >= d->look_at) {
        bool busy = false;
        for (int g = 0; g < GATES; g++)
            busy |= d->gates[g].on;
        d->look_at = now + (busy ? LOOK : IDLE_LOOK);
        run_pump(p, d);
        watch_supplies(p, d);
        if (d->mode == READY) {
            d->look_at = sooner(d->look_at, watch_transistors(p, d));
            amplify(p, d);
        }
    }
    /* First whatever goes off. */
    unsigned want = wanted(d);
    for (int off = 1; off >= 0; off--)
        for (int g = 0; g < GATES; g++)
            if ((want >> g & 1) != (unsigned)off)
                next = sooner(next, advance(p, d, g, !off));
    if (d->mode != ASLEEP)
        next = sooner(next, d->look_at);
    if (d->mode == STARTING)
        next = sooner(next, d->until);
    if (d->count)
        next = sooner(next, d->line[d->first].at);
    if (now < d->warned_to)
        next = sooner(next, d->warned_to);
    else
        show(p, d);
    next = sooner(next, ignores(p, d));
    d->next = next;
    nh_wake_at(p, sooner(next, buck_go_on(p, &d->buck)));
}

static void enable(nh_part *p, driver *d, bool high) {
    if (!high) {
        d->low_at = nh_now(p);
        return;
    }
    nh_time low = d->low_at == NH_NEVER ? 0 : nh_now(p) - d->low_at;
    d->low_at = NH_NEVER;
    if (d->mode == ASLEEP) {
        start(p, d);
        return;
    }
    if (low >= QUICK)
        nh_fault(p, "EN_GATE was low for %.1f us: between 10 us and 20 us the chip may hang until its supply is gone",
                 (double)low / NH_US);
    clear_faults(p, d);
}

/* ------------------------------------------------------------------------ SPI */

#if BY_SPI
static void take_word(nh_part *p, driver *d) {
    unsigned address = d->in >> 11 & 15;
    uint16_t data = d->in & 0x7ff;
    if (address >= REGISTERS) {
        nh_fault(p, "there is no register %u", address);
        d->reply = 0;
        return;
    }
    if (d->in >> 15) {
        d->reply = (uint16_t)(address << 11 | d->reg[address]);
        if (address == STATUS1)
            d->reg[STATUS1] &= ~OVERCURRENT; /* [7.3.4.1] */
        return;
    }
    if (address < CONTROL1) {
        nh_fault(p, "write to register %u, which is read-only", address);
    } else {
        if (address == CONTROL1 && (data ^ d->reg[CONTROL1]) & THREE_PWM && d->inputs)
            nh_fault(p, "PWM_MODE changed while inputs are high: take all INH_x and INL_x low before");
        d->reg[address] = data;
        if (address == CONTROL1 && data & GATE_RESET) {
            d->reg[CONTROL1] &= (uint16_t)~GATE_RESET;
            clear_faults(p, d);
        }
    }
    d->reply = (uint16_t)(STATUS1 << 11 | d->reg[STATUS1]);
}

static void select_chip(nh_part *p, driver *d, bool high) {
    bool silent = d->mode != READY || d->low_supply;
    if (high) {
        if (d->selected && d->bits != 16) {
            nh_fault(p, "SPI word of %u bits: they are 16 bits long, this one is ignored", d->bits);
            d->reply = 0x8000;
        } else if (d->selected && !silent) {
            take_word(p, d);
        }
        d->selected = false;
        nh_drive(p, PIN_SDO, NH_Z);
        go_on(p, d);
        return;
    }
    if (silent)
        nh_fault(p,
                 "SPI while the chip does not listen: it is ready 5 ms, at worst 10 ms, after EN_GATE has gone high");
    if (nh_level(p, PIN_SCLK))
        nh_fault(p, "SCLK is high when nSCS falls: the clock rests low (SPI mode 1)");
    d->selected = true;
    d->bits = 0;
    d->in = 0;
    d->clock_at = 0;
    d->out = silent ? 0 : d->reply;
}

static bool give(const driver *d) {
    return d->bits < 16 && d->out >> (15 - d->bits) & 1;
}

static void take(driver *d, bool bit) {
    if (d->bits < 16)
        d->in = (uint16_t)(d->in << 1 | bit);
    if (d->bits < 255)
        d->bits++;
}

/* Data goes out with the rising edge and is taken in with the falling one. */
static void clock(nh_part *p, driver *d, bool high) {
    if (!d->selected)
        return;
    if (!high) {
        take(d, nh_level(p, PIN_SDI));
        return;
    }
    if (d->clock_at && nh_now(p) - d->clock_at < 95 * NH_NS)
        nh_fault(p, "SCLK period of %.0f ns, at least 100 ns are needed", (double)(nh_now(p) - d->clock_at) / NH_NS);
    d->clock_at = nh_now(p);
    nh_drive(p, PIN_SDO, give(d) ? NH_HIGH : NH_LOW);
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
    *d = (driver){.low_at = NH_NEVER};
    for (int g = 0; g < GATES; g++)
        hold(p, d, g, true, false);
    stop(p, d);
    buck_off(p, &d->buck);
    if (!on)
        return;
    /* All but that of EN_GATE only while it is high, but in standby nobody looks at them. */
    static const int DOWN[] = {PIN_EN_GATE, PIN_DC_CAL, PIN_INH_A, PIN_INL_A,
                               PIN_INH_B,   PIN_INL_B,  PIN_INH_C, PIN_INL_C};
    for (unsigned i = 0; i < sizeof DOWN / sizeof *DOWN; i++)
        nh_pull(p, DOWN[i], NH_LOW);
#if BY_SPI
    nh_pull(p, PIN_NSCS, NH_LOW);
    nh_pull(p, PIN_SDI, NH_LOW);
    nh_pull(p, PIN_SCLK, NH_LOW);
    nh_listen(p, PORT_SPI, &(nh_msg){.bits = 1, .flags = NH_CPHA});
#endif
    if (nh_level(p, PIN_EN_GATE))
        start(p, d);
    go_on(p, d);
}

static void wake(nh_part *p, void *state) {
    driver *d = state;
    if (nh_now(p) < d->next)
        nh_wake_at(p, sooner(d->next, buck_go_on(p, &d->buck)));
    else
        go_on(p, d);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    driver *d = state;
#if BY_SPI
    if (pin == PIN_NSCS)
        select_chip(p, d, high);
    if (pin == PIN_SCLK)
        clock(p, d, high);
    if (pin == PIN_NSCS || pin == PIN_SCLK || pin == PIN_SDI)
        return;
#else
    if (d->mode == READY && (pin == PIN_M_PWM || pin == PIN_M_OC || pin == PIN_GAIN))
        read_pins(p, d);
#endif
    if (pin == PIN_EN_GATE)
        enable(p, d, high);
    for (int g = 0; g < GATES; g++) {
        if (pin != INPUT[g] || d->mode != READY)
            continue;
        if (d->count == CHANGES) {
            nh_fault(p, "the inputs change %d times within %d ns", CHANGES, (int)(PROPAGATION / NH_NS));
            break;
        }
        d->line[(d->first + d->count++) % CHANGES] = (change){nh_now(p) + PROPAGATION, read_inputs(p)};
    }
    go_on(p, d);
}

const nh_model drv8301 = {
    .name = "drv8301",
    .state_size = sizeof(driver),
    .power = power,
    .wake = wake,
    .edge = edge,
#if BY_SPI
    .spi = spi,
#endif
};
