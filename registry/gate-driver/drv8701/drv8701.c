/* TI DRV8701E: gate driver for one full bridge, after SLVSCX5B (July 2015). Numbers in brackets
 * are its sections. The gates are driven by the circuit elements of the package, whose currents
 * are set here.
 *
 * Not in here: the temperature of the chip, and with it TSD; the ripple of the charge pump; the
 * time that the amplifier takes to settle. */
#include "model/flying/flying.h"
#include "model/ignored/ignored.h"
#include "nh_model.h"

/* 6.5. Typical values, or the only one there is. */
#define PROPAGATION (500 * NH_NS)
#define WAKE_TIME NH_MS
#define SLEEP_AFTER (100 * NH_US)
#define DRIVE_TIME (2500 * NH_NS)
#define DEAD_TIME (150 * NH_NS) /* 7.3.7 */
#define HOLD_SOURCE 6e-3
#define HOLD_SINK 25e-3
#define STRONG_HIGH 490e-3
#define STRONG_LOW 690e-3
#define ACTIVE_AMPS 6e-3
#define SLEEP_AMPS 9e-6
#define UVLO_FALLING 5.6 /* the middle of what is allowed, like the next */
#define UVLO_RISING 5.75
#define UVLO_DEGLITCH (10 * NH_US)
#define PUMP_LEAST 2.8
#define PUMP_STEP 0.05 /* the pump follows VM in such steps */
#define GAIN 20
#define OFFSET 50e-3
#define SO_STEP 0.5e-3 /* so does SO, in finer ones */
#define OFF_TIME (25 * NH_US)
#define BLANKING (2 * NH_US)
#define TRIP 1.0
#define TRIP_DEGLITCH (4500 * NH_NS)
#define RETRY_TIME (3 * NH_MS)
/* 7.3.13.4 checks gates against this. That the drivers wait for each other at the same level is an
 * estimate. */
#define GATE_LEVEL 1.0
#define HANDSHAKE (20 * NH_NS)

/* How often currents and supplies are looked at, at most and at least. */
#define LOOK (5 * NH_US)
#define SOON (200 * NH_NS)
#define IDLE_LOOK (10 * NH_US)
#define WAKE_LOOK (100 * NH_US)

enum { GATES = 4 }; /* high 1, low 1, high 2, low 2 */
static const int GATE[GATES] = {PIN_GH1, PIN_GL1, PIN_GH2, PIN_GL2};
static const int NODE[2] = {PIN_SH1, PIN_SH2};
static const int UP[GATES] = {ELEM_H1_UP_AMPS, ELEM_L1_UP_AMPS, ELEM_H2_UP_AMPS, ELEM_L2_UP_AMPS};
static const int DOWN[GATES] = {ELEM_H1_DOWN_AMPS, ELEM_L1_DOWN_AMPS, ELEM_H2_DOWN_AMPS, ELEM_L2_DOWN_AMPS};
static const char *const NAME[GATES] = {"high 1", "low 1", "high 2", "low 2"};

typedef enum { ASLEEP, WAKING, READY, CLOSING } mode;

typedef struct gate {
    bool on;
    bool driving; /* with the high current, until `since` plus DRIVE_TIME */
    bool low;     /* it has been seen below GATE_LEVEL */
    nh_time since, low_since;
    nh_time over_since; /* of the voltage across its transistor, or NH_NEVER */
} gate;

typedef struct change {
    nh_time at;
    uint8_t inputs;
} change;
enum { CHANGES = 8 };
enum { ENABLE = 1, PHASE = 2 };

typedef struct driver {
    uint8_t mode;
    nh_time until;
    bool stopped;          /* by a fault, until `retry_at` */
    bool low_supply;       /* UVLO */
    bool pumped;           /* CPUV */
    nh_time retry_at;      /* or NH_NEVER */
    nh_time supply_low_at; /* or NH_NEVER */
    nh_time sense_since;   /* of a voltage at SP that is too high, or NH_NEVER */
    double pump_volts, so_volts;
    double source, sink;
    bool high_watched;

    change line[CHANGES]; /* inputs on their way through the chip */
    uint8_t first, count;
    uint8_t inputs;

    nh_time brake_until; /* of the current regulation */
    bool braking;
    nh_time drive_since; /* when the bridge was last told to drive, or NH_NEVER */
    double seen;         /* at SP, at `seen_at` */
    nh_time seen_at;

    gate gates[GATES];
    nh_time look_at;
    flying flying;
    ignored ignored;
} driver;

static nh_time sooner(nh_time a, nh_time b) {
    return a < b ? a : b;
}

/* --------------------------------------------------------------------- gates */

static double gate_volts(nh_part *p, int g) {
    return nh_volts(p, GATE[g]) - (g % 2 ? 0 : nh_volts(p, NODE[g / 2]));
}

static void push(nh_part *p, int g, double up, double down) {
    nh_tune(p, UP[g], up);
    nh_tune(p, DOWN[g], down);
}

static void turn(nh_part *p, driver *d, int g, bool on, double amps) {
    gate *x = &d->gates[g];
    x->on = on;
    x->driving = true;
    x->low = false;
    x->since = nh_now(p);
    x->over_since = NH_NEVER;
    push(p, g, on ? amps : 0, on ? 0 : amps);
}

static bool is_low(nh_part *p, gate *x, int g) {
    if (x->on)
        return false;
    if (!x->low && gate_volts(p, g) < GATE_LEVEL) {
        x->low = true;
        x->low_since = nh_now(p);
    }
    return x->low;
}

static void show_fault(nh_part *p, const driver *d) {
    bool low = d->mode == READY && (d->stopped || d->low_supply || d->pumped);
    nh_drive(p, PIN_NFAULT, low ? NH_LOW : NH_HIGH);
    nh_drive(p, PIN_SNSOUT, d->mode == READY && d->braking && !low ? NH_LOW : NH_HIGH);
}

static void all_off(nh_part *p, driver *d) {
    for (int g = 0; g < GATES; g++) {
        turn(p, d, g, false, HOLD_SINK);
        d->gates[g].driving = false;
    }
    d->braking = false;
    d->drive_since = d->sense_since = NH_NEVER;
}

static void stop(nh_part *p, driver *d) {
    all_off(p, d);
    d->stopped = true;
    d->retry_at = nh_now(p) + RETRY_TIME;
    show_fault(p, d);
}

/* The end of tDRIVE. */
static void settle(nh_part *p, driver *d, int g) {
    gate *x = &d->gates[g];
    double volts = gate_volts(p, g);
    x->driving = false;
    push(p, g, x->on ? HOLD_SOURCE : 0, x->on ? 0 : HOLD_SINK);
    if (x->on ? volts >= GATE_LEVEL : volts <= GATE_LEVEL)
        return;
    nh_note(p, "gate drive fault: the gate of transistor %s is at %.1f V, 2.5 us after it was switched %s", NAME[g],
            volts, x->on ? "on" : "off");
    stop(p, d);
}

static bool off(const driver *d) {
    return d->stopped || d->low_supply || d->pumped;
}

/* Table 1, one bit for each gate. */
static unsigned wanted(const driver *d) {
    if (off(d))
        return 0;
    if (d->braking || !(d->inputs & ENABLE))
        return 0xa;
    return d->inputs & PHASE ? 0x9 : 0x6;
}

/* Moves one gate towards what is wanted. Returns when to look again. */
static nh_time advance(nh_part *p, driver *d, int g, bool want) {
    gate *x = &d->gates[g], *other = &d->gates[g ^ 1];
    nh_time now = nh_now(p), next = NH_NEVER;
    if (x->driving && now >= x->since + DRIVE_TIME)
        settle(p, d, g);
    if (off(d))
        return NH_NEVER;
    if (x->on && !want)
        turn(p, d, g, false, d->sink);
    if (!x->on && want) {
        if (is_low(p, other, g ^ 1) && now >= other->low_since + DEAD_TIME) {
            turn(p, d, g, true, d->source);
            /* What couples into the other gate while the output moves is taken away. */
            other->driving = true;
            other->since = now;
            push(p, g ^ 1, 0, g % 2 ? STRONG_HIGH : STRONG_LOW);
            next = now + DRIVE_TIME;
        } else {
            next = other->low ? other->low_since + DEAD_TIME : now + HANDSHAKE;
        }
    }
    if (x->driving)
        next = sooner(next, x->since + DRIVE_TIME);
    return next;
}

/* -------------------------------------------------------------- what it watches */

static bool lasts(nh_part *p, nh_time *since, bool over) {
    if (!over) {
        *since = NH_NEVER;
        return false;
    }
    if (*since == NH_NEVER)
        *since = nh_now(p);
    return nh_now(p) >= *since + TRIP_DEGLITCH;
}

/* Returns when to look again, if a deglitch time runs. */
static nh_time watch_overcurrent(nh_part *p, driver *d) {
    nh_time next = NH_NEVER;
    double sense = nh_volts(p, PIN_SP);
    for (int g = 0; g < GATES && !off(d); g++) {
        gate *x = &d->gates[g];
        double node = nh_volts(p, NODE[g / 2]);
        double volts = !x->on ? 0 : g % 2 ? node - sense : d->high_watched ? nh_volts(p, PIN_VM) - node : 0;
        if (lasts(p, &x->over_since, volts > TRIP)) {
            nh_note(p, "overcurrent: %.1f V across transistor %s, all are off for 3 ms", volts, NAME[g]);
            stop(p, d);
        } else if (x->over_since != NH_NEVER) {
            next = sooner(next, x->over_since + TRIP_DEGLITCH);
        }
    }
    if (!off(d) && lasts(p, &d->sense_since, sense > TRIP)) {
        nh_note(p, "overcurrent: %.1f V at SP, all transistors are off for 3 ms", sense);
        stop(p, d);
    } else if (d->sense_since != NH_NEVER) {
        next = sooner(next, d->sense_since + TRIP_DEGLITCH);
    }
    return next;
}

static double amplify(nh_part *p, driver *d) {
    double top = nh_volts(p, PIN_AVDD);
    double out = GAIN * (nh_volts(p, PIN_SP) - nh_volts(p, PIN_SN)) + OFFSET;
    double shown = out < 0 ? 0 : out > top ? top : out, change = shown - d->so_volts;
    if (change > SO_STEP || change < -SO_STEP) {
        d->so_volts = shown;
        nh_tune(p, ELEM_SO_VOLTS, shown);
    }
    return shown;
}

/* 7.3.3. Returns when the current is expected at its limit. */
static nh_time regulate(nh_part *p, driver *d) {
    nh_time now = nh_now(p), next = now + LOOK;
    double volts = amplify(p, d), limit = nh_volts(p, PIN_VREF);
    if (d->braking || d->drive_since == NH_NEVER)
        return next;
    if (now < d->drive_since + BLANKING) {
        d->seen_at = 0;
        return d->drive_since + BLANKING;
    }
    if (volts > limit) {
        d->braking = true;
        d->brake_until = now + OFF_TIME;
        d->drive_since = NH_NEVER;
        show_fault(p, d);
        return now;
    }
    if (d->seen_at && now > d->seen_at && volts > d->seen) {
        double rest = (limit - volts) / (volts - d->seen) * (double)(now - d->seen_at);
        next = now + (rest > (double)LOOK ? LOOK : rest < (double)SOON ? SOON : (nh_time)rest);
    }
    if (!d->seen_at)
        next = now + SOON;
    d->seen = volts;
    d->seen_at = now;
    return next;
}

/* VCP over VM, from table 6.5: typical volts of an unloaded pump. */
static double pump_goal(double vm) {
    if (vm >= 12)
        return 9.5;
    if (vm >= 8)
        return 6.4 + (vm - 8) * (9.5 - 6.4) / 4;
    vm = 4 + (vm - 5.9) * (6.4 - 4) / 2.1;
    return vm < 0 ? 0 : vm;
}

static void set_pump(nh_part *p, driver *d, bool on) {
    double volts = on && d->flying.good ? pump_goal(nh_volts(p, PIN_VM)) : 0, change = volts - d->pump_volts;
    if (volts != 0 && change < PUMP_STEP && change > -PUMP_STEP)
        return;
    d->pump_volts = volts;
    nh_tune(p, ELEM_PUMP_VOLTS, volts);
}

/* Table 7: without enough supply DVDD alone goes on. */
static void set_analog(nh_part *p, driver *d, bool on) {
    set_pump(p, d, on);
    nh_tune(p, ELEM_ANALOG_ON_VOLTS, on ? 5 : 0);
}

static void set_supplies(nh_part *p, driver *d, bool on) {
    if (on)
        flying_begin(p, &d->flying, ELEM_LIFT_VOLTS);
    else
        flying_end(p, &d->flying, ELEM_LIFT_VOLTS);
    set_analog(p, d, on);
    nh_tune(p, ELEM_LOGIC_ON_VOLTS, on ? 5 : 0);
    nh_load(p, PIN_VM, on ? ACTIVE_AMPS : SLEEP_AMPS);
    if (!on) {
        d->so_volts = 0;
        nh_tune(p, ELEM_SO_VOLTS, 0);
    }
}

static void watch_supplies(nh_part *p, driver *d) {
    double volts = nh_volts(p, PIN_VM);
    if (volts >= UVLO_FALLING)
        d->supply_low_at = NH_NEVER;
    else if (d->supply_low_at == NH_NEVER)
        d->supply_low_at = nh_now(p);
    if (!d->low_supply && d->supply_low_at != NH_NEVER && nh_now(p) >= d->supply_low_at + UVLO_DEGLITCH) {
        nh_note(p, "supply of %.1f V: the gates are off below %.1f V", volts, UVLO_FALLING);
        d->low_supply = true;
        all_off(p, d);
        set_analog(p, d, false);
    } else if (d->low_supply && volts > UVLO_RISING) {
        d->low_supply = false;
        d->pumped = true; /* until the pump has its voltage again */
        set_analog(p, d, true);
    }
    if (d->low_supply) {
        show_fault(p, d);
        return;
    }
    set_pump(p, d, true);
    bool weak = nh_volts(p, PIN_VCP) - volts < PUMP_LEAST;
    if (weak && !d->pumped) {
        nh_note(p, "charge pump at %.1f V above the supply: the gates are off below %.1f V",
                nh_volts(p, PIN_VCP) - volts, PUMP_LEAST);
        all_off(p, d);
    }
    d->pumped = weak;
    show_fault(p, d);
}

/* Figure 27 and table 5. */
static void read_strength(nh_part *p, driver *d) {
    static const double LEVEL[] = {0.1, 1.3, 2.5, 3.7, 4.3}, SOURCE[] = {6e-3, 12.5e-3, 25e-3, 100e-3, 150e-3, 25e-3},
                        SINK[] = {12.5e-3, 25e-3, 50e-3, 200e-3, 300e-3, 50e-3};
    double volts = nh_volts(p, PIN_IDRIVE);
    int i = 0;
    while (i < 5 && volts > LEVEL[i])
        i++;
    d->source = SOURCE[i];
    d->sink = SINK[i];
    d->high_watched = i < 5;
}

/* ------------------------------------------------------------------ operation */

static uint8_t read_inputs(nh_part *p) {
    return (uint8_t)((nh_level(p, PIN_EN) ? ENABLE : 0) | (nh_level(p, PIN_PH) ? PHASE : 0));
}

static void enter(nh_part *p, driver *d, mode next, nh_time time) {
    d->mode = (uint8_t)next;
    d->until = time == NH_NEVER ? NH_NEVER : nh_now(p) + time;
    if (next != READY) {
        all_off(p, d);
        d->stopped = d->low_supply = d->pumped = false;
        d->retry_at = d->supply_low_at = NH_NEVER;
    }
    if (next == WAKING || next == ASLEEP)
        set_supplies(p, d, next == WAKING);
    if (next == READY) {
        read_strength(p, d);
        d->inputs = read_inputs(p);
        d->count = 0;
        d->look_at = nh_now(p);
    }
    show_fault(p, d);
}

static void look(nh_part *p, driver *d) {
    nh_time now = nh_now(p);
    watch_supplies(p, d);
    if (!d->low_supply)
        read_strength(p, d);
    nh_time next = watch_overcurrent(p, d);
    next = sooner(next, regulate(p, d));
    d->look_at = off(d) ? now + IDLE_LOOK : next;
}

static void run(nh_part *p, driver *d) {
    nh_time now = nh_now(p);
    while (d->count && d->line[d->first].at <= now) {
        d->inputs = d->line[d->first].inputs;
        d->first = (uint8_t)((d->first + 1) % CHANGES);
        d->count--;
    }
    if (d->retry_at <= now) {
        d->retry_at = NH_NEVER;
        d->stopped = false;
        show_fault(p, d);
    }
    if (d->braking && now >= d->brake_until) {
        d->braking = false;
        show_fault(p, d);
    }
    if (now >= d->look_at)
        look(p, d);

    bool drives = !off(d) && !d->braking && d->inputs & ENABLE;
    unsigned want = wanted(d);
    nh_time next = NH_NEVER;
    if (!drives)
        d->drive_since = NH_NEVER;
    for (int turn_off = 1; turn_off >= 0; turn_off--) /* first whatever goes off */
        for (int g = 0; g < GATES; g++)
            if ((want >> g & 1) != (unsigned)turn_off) {
                bool was = d->gates[g].on;
                next = sooner(next, advance(p, d, g, !turn_off));
                /* The blanking begins when the high side turns on. */
                if (drives && g % 2 == 0 && !was && d->gates[g].on)
                    d->drive_since = now;
            }
    if (d->drive_since == now)
        d->look_at = sooner(d->look_at, now + BLANKING);
    if (d->count)
        next = sooner(next, d->line[d->first].at);
    if (d->braking)
        next = sooner(next, d->brake_until);
    next = sooner(next, sooner(d->look_at, d->retry_at));
    nh_wake_at(p, next > now ? next : now + HANDSHAKE);
}

static void go_on(nh_part *p, driver *d) {
    static const char *const WHY[] = {0, "nSLEEP is low"};
    nh_time now = nh_now(p);
    nh_time told = ignored_ask(p, &d->ignored, nh_level(p, PIN_EN), !nh_level(p, PIN_NSLEEP), WHY);
    if (now >= d->until) {
        if (d->mode == WAKING)
            enter(p, d, READY, NH_NEVER);
        else if (d->mode == CLOSING)
            enter(p, d, ASLEEP, NH_NEVER);
    }
    if (d->mode == READY) {
        run(p, d);
        return;
    }
    if (d->mode == WAKING) {
        nh_time looks = flying_look(p, &d->flying, ELEM_LIFT_VOLTS, PIN_CPL, "CPH and CPL");
        set_pump(p, d, true);
        nh_wake_at(p, sooner(looks, sooner(d->until, now + WAKE_LOOK)));
        return;
    }
    nh_wake_at(p, sooner(d->until, told));
}

static void power(nh_part *p, void *state, bool on) {
    driver *d = state;
    if (!on)
        return;
    nh_pull(p, PIN_PH, NH_LOW);
    nh_pull(p, PIN_EN, NH_LOW);
    nh_pull(p, PIN_NSLEEP, NH_LOW);
    enter(p, d, ASLEEP, NH_NEVER);
    if (nh_level(p, PIN_NSLEEP))
        enter(p, d, WAKING, WAKE_TIME);
    go_on(p, d);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    driver *d = state;
    if (pin == PIN_NSLEEP) {
        if (high && d->mode == ASLEEP)
            enter(p, d, WAKING, WAKE_TIME);
        else if (high && d->mode == CLOSING)
            enter(p, d, READY, NH_NEVER);
        else if (!high && d->mode != ASLEEP)
            enter(p, d, CLOSING, SLEEP_AFTER);
    } else if ((pin == PIN_EN || pin == PIN_PH) && d->mode == READY) {
        nh_time at = nh_now(p) + PROPAGATION;
        change *last = &d->line[(d->first + d->count + CHANGES - 1) % CHANGES];
        if (!d->count || (last->at != at && d->count < CHANGES)) {
            last = &d->line[(d->first + d->count) % CHANGES];
            d->count++;
        }
        *last = (change){at, read_inputs(p)};
    }
    go_on(p, d);
}

const nh_model drv8701 = {
    .name = "drv8701",
    .state_size = sizeof(driver),
    .power = power,
    .wake = wake,
    .edge = edge,
};
