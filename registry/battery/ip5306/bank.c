/* IP5306: one coil, which steps down into the cell or up out of it. Typical values of the sheet, V1.10. */
#include "nh_model.h"
enum { PORT = PIN_VIN };
/* The step-up converter lives on the cell. */
#undef PIN_VIN
#define PIN_VIN PIN_BAT
#define PIN_FB PIN_VOUT
#define PIN_EN PIN_KEY
#include "model/boost/boost.h"

static const boost_numbers UP = {
    .hertz = 500e3,
    .volts = 5.1,
    .rest = 5.115,
    .pulses = 1,
    .through = 1.05,
    .again = 0.97,
    .too_much = 5.6,
    .enough = 5.4,
    .gain = 14,
    .lag = 90e-6,
    .henries = 1e-6,
    .most = 5.5,
    .shortest = 100e-9,
    .least_off = 100e-9,
    .charge_low = 2.2,
    .charge_from = 0.5,
    .charge_more = 0,
    .weak = 1.8,
    .rise = 1e-3,
    .quiet_in = 0.5e-3,
    .quiet_out = 20e-6,
    .off = 50e-6,
    .transition = 5e-9,
    .charge = 5e-9,
};

#define TICK NH_MS
#define POLL (5 * NH_MS) /* while it sleeps */

/* VIN */
#define PORT_ON 4.5
#define PORT_OFF 4.3
#define PORT_WEAK 4.65
#define PORT_GAIN 20.0 /* amperes given up for each volt below that */

/* The charge. */
#define FULL_VOLTS 4.2
#define AGAIN_VOLTS 4.1
#define CHARGE_AMPS 2.1
#define TRICKLE_VOLTS 2.9
#define TRICKLE_AMPS 0.1
#define END_AMPS 0.15
#define END_TICKS 20
#define HOLD_GAIN 20e3 /* amperes in a second for each volt below FULL_VOLTS */
#define HOURS (24 * 3600.0)

/* The output. */
#define EMPTY_VOLTS 3.0
#define LOW_VOLTS 4.4
#define LOW_TIME (30 * NH_MS)
#define MOST_AMPS 3.5
#define SHORT_TIME (150 * NH_US)
#define DIODE_VOLTS 0.7 /* of the high side, as in `stage` */
#define LIGHT_AMPS 45e-3
#ifndef LIGHT_TIME /* a test is in a hurry */
#define LIGHT_TIME (32 * NH_S)
#endif

#define PRESS_TIME (50 * NH_MS)
#define LONG_TIME (2 * NH_S)

typedef enum mode { SLEEPS, STEPS_UP, CHARGES, CHARGED } mode;

typedef struct chip {
    boost_state up;
    nh_time woke; /* the last look while it steps up */
    uint8_t mode;
    bool pressed, shut; /* the button, and that this press has switched off */
    bool was_up;        /* the output has reached its voltage */
    nh_time tick, press, good, heavy, begun, shorted;
    double hold, from, amps, share; /* of the charge */
    double coil;                    /* amperes at the last look, while it steps up */
    double carried;                 /* coulombs into VOUT since the last tick */
    double mean;                    /* amperes there */
    int ending, level, phase;
} chip;

static double seconds(nh_time from, nh_time to) {
    return (double)(to - from) / (double)NH_S;
}

static void sleep(nh_part *p, chip *c, const char *why) {
    if (why)
        nh_note(p, "%s: it switches off", why);
    boost_stop(p, &UP, &c->up);
    c->mode = SLEEPS;
}

static void step_up(nh_part *p, chip *c) {
    if (nh_volts(p, PIN_BAT) < EMPTY_VOLTS + 0.1) {
        nh_note(p, "the cell is empty: the output stays off");
        return;
    }
    boost_begin(p, &UP, &c->up);
    c->mode = STEPS_UP;
    c->was_up = false;
    c->good = c->heavy = c->shorted = nh_now(p);
    c->carried = c->mean = c->coil = 0;
}

/* Coulombs that have gone into VOUT since the last look, a period ago. The high side is closed in the middle of a
 * period, so its mean current is that of both ends. After the last pulse the coil empties itself through the diode of
 * the high side: with little load that is a good part of the whole. */
static double delivered(nh_part *p, chip *c) {
    double before = c->coil, now = nh_amps(p, ELEMENT_SENSE);
    c->coil = now;
    if (c->up.phase != BOOST_WAITS)
        return (c->up.share > 0 ? c->up.share : 0) * (before + now) / 2 / UP.hertz;
    if (before <= now)
        return 0;
    double across = nh_volts(p, PIN_VOUT) + DIODE_VOLTS - nh_volts(p, PIN_BAT);
    return UP.henries * (before * before - now * now) / 2 / (across > 0.1 ? across : 0.1);
}

/* The bridge steps down from VOUT, which VIN feeds, into the cell. */
static void charge(nh_part *p, chip *c) {
    if (c->mode == STEPS_UP)
        boost_stop(p, &UP, &c->up);
    c->mode = CHARGES;
    c->begun = nh_now(p);
    c->from = nh_volts(p, PIN_BAT);
    c->hold = c->amps = c->ending = 0;
    c->share = -1;
    nh_tune(p, ELEM_PATH_CLOSED, 1);
    nh_tune(p, ELEM_PORT_AMPS, 2e-3);
}

static void cut_port(nh_part *p, chip *c, bool on) {
    nh_tune(p, ELEM_STAGE_ON, 0);
    nh_tune(p, ELEM_PORT_AMPS, 100e-6);
    if (!on) {
        nh_tune(p, ELEM_PATH_CLOSED, 0);
        c->mode = SLEEPS;
        nh_tune(p, ELEM_PASS_OHMS, BOOST_CUT);
    } else
        c->mode = CHARGED;
}

/* One period of 2 us. The current wanted, and the share that brings the coil there. */
static void charge_step(nh_part *p, chip *c) {
    double cell = nh_volts(p, PIN_BAT), out = nh_volts(p, PIN_VOUT), port = nh_volts(p, PORT);
    if (c->share >= 0 && port < PORT_OFF) {
        cut_port(p, c, false);
        step_up(p, c);
        return;
    }
    if (out < PORT_OFF - 0.3)
        return; /* the capacitors at VOUT fill first */
    double step = 1 / UP.hertz, amps = c->share < 0 ? 0 : -nh_amps(p, ELEMENT_SENSE);
    if (c->share < 0) {
        nh_tune(p, ELEM_PASS_OHMS, BOOST_THROUGH);
        nh_tune(p, ELEM_STAGE_DUTY, cell / out);
        nh_tune(p, ELEM_STAGE_ON, 1);
        c->share = cell / out;
        return;
    }
    c->from += 0.3 * (c->share * out - UP.henries * (amps - c->amps) / step - c->from);
    c->amps = amps;
    c->hold = boost_between(c->hold + HOLD_GAIN * (FULL_VOLTS - cell) * step, 0, CHARGE_AMPS);
    double wanted = cell < TRICKLE_VOLTS ? TRICKLE_AMPS : c->hold;
    if (port < PORT_WEAK) {
        wanted = boost_between(wanted - PORT_GAIN * (PORT_WEAK - port), 0, wanted);
        c->hold = c->hold < wanted + 0.2 ? c->hold : wanted + 0.2;
    }
    double share = boost_between((c->from + 0.3 * UP.henries * (wanted - amps) / step) / out, 0, 0.98);
    double change = share > c->share ? share - c->share : c->share - share;
    if (change >= 0.0002) {
        nh_tune(p, ELEM_STAGE_DUTY, share);
        c->share = share;
    }
}

/* How many of the four. */
static int filled(double volts, int before) {
    static const double FROM[] = {EMPTY_VOLTS, 3.3, 3.62, 3.75, 3.95};
    int now = 0;
    while (now < 5 && volts >= FROM[now])
        now++;
    /* A little more to come back up. */
    return now > before && before >= 0 && volts < FROM[now - 1] + 0.02 ? now - 1 : now;
}

/* D1 and D3 light with LED3 low, D2 and D4 with LED3 high. */
static void show(nh_part *p, chip *c) {
    static const int PINS[] = {PIN_LED1, PIN_LED2};
    bool lit[4] = {false}, blink = nh_now(p) / (NH_S / 3) % 2 == 0;
    if (c->mode != SLEEPS)
        for (int i = 0; i < 4; i++) {
            if (c->mode == STEPS_UP)
                lit[i] = c->level >= i + 2 || (i == 0 && c->level == 1 && blink);
            else
                lit[i] = c->mode == CHARGED || i + 1 < c->level || (blink && i + 1 == (c->level > 1 ? c->level : 1));
        }
    c->phase = !c->phase;
    bool any = c->phase ? lit[1] || lit[3] : lit[0] || lit[2];
    nh_drive(p, PIN_LED3, !any ? NH_Z : c->phase ? NH_HIGH : NH_LOW);
    for (int i = 0; i < 2; i++)
        nh_drive(p, PINS[i], !lit[2 * i + c->phase] ? NH_Z : c->phase ? NH_LOW : NH_HIGH);
}

static void watch_output(nh_part *p, chip *c, nh_time now) {
    double out = nh_volts(p, PIN_VOUT);
    c->mean = c->carried / seconds(0, TICK);
    c->carried = 0;
    if (out >= LOW_VOLTS) {
        c->good = now;
        c->was_up = true;
    }
    if (c->mean > LIGHT_AMPS)
        c->heavy = now;
    if (nh_volts(p, PIN_BAT) < EMPTY_VOLTS)
        sleep(p, c, "the cell is empty");
    else if (now - c->good >= LOW_TIME)
        sleep(p, c, "the output has been below 4.4 V for 30 ms");
    else if (now - c->heavy >= LIGHT_TIME)
        sleep(p, c, "less than 45 mA for 32 s");
}

static void watch(nh_part *p, chip *c) {
    nh_time now = nh_now(p);
    double port = nh_volts(p, PORT);
    if (c->pressed && !c->shut && now - c->press >= LONG_TIME) {
        c->shut = true;
        if (c->mode == STEPS_UP)
            sleep(p, c, 0);
    }
    bool charging = c->mode == CHARGES || c->mode == CHARGED;
    if (!charging && port > PORT_ON)
        charge(p, c);
    else if (charging && port < PORT_OFF) {
        cut_port(p, c, false);
        step_up(p, c);
    } else if (c->mode == STEPS_UP)
        watch_output(p, c, now);
    else if (c->mode == CHARGES) {
        c->ending = c->amps < END_AMPS && nh_volts(p, PIN_BAT) > AGAIN_VOLTS ? c->ending + 1 : 0;
        bool late = seconds(c->begun, now) > HOURS;
        if (late)
            nh_note(p, "24 hours have passed: the charge ends");
        if (c->ending >= END_TICKS || late)
            cut_port(p, c, true);
    } else if (c->mode == CHARGED && nh_volts(p, PIN_BAT) < AGAIN_VOLTS)
        charge(p, c);
    c->level = filled(nh_volts(p, PIN_BAT), c->level);
    show(p, c);
}

static void plan(nh_part *p, chip *c) {
    if (c->mode == STEPS_UP && c->up.slept) {
        nh_time next = nh_now(p) + BOOST_SLEEPS;
        nh_wake_at(p, next < c->tick ? next : c->tick);
        return;
    }
    if (c->mode == STEPS_UP || c->mode == CHARGES) {
        boost_next(p, &UP);
        return;
    }
    c->phase = 0;
    /* The coil has to empty itself before the output is cut off. */
    nh_time soon = nh_now(p) + 10 * boost_period(&UP);
    nh_wake_at(p, c->mode == SLEEPS && c->up.ohms < BOOST_CUT && soon < c->tick ? soon : c->tick);
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    *c = (chip){.level = -1};
    if (!on)
        return;
    c->up = (boost_state){.drawn = -1, .ohms = -1};
    boost_stop(p, &UP, &c->up);
    c->tick = nh_now(p) + TICK;
    nh_wake_at(p, c->tick);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    if (c->mode == STEPS_UP) {
<<<<<<< HEAD
        /* It slept because its current stayed the same. */
        bool slept = c->up.slept;
        double lasts = slept ? seconds(c->woke, now) : 1 / UP.hertz;
        c->woke = now;
        boost_wake(p, &UP, &c->up);
        /* What the high side lets through in a period. */
        double amps = c->up.phase == BOOST_RUNS || c->up.phase == BOOST_PASSES ? c->up.amps * c->up.share : 0;
        c->carried += amps * lasts;
        if ((c->up.phase != BOOST_CHARGES && amps < MOST_AMPS) || !c->was_up || slept)
=======
        double charge = delivered(p, c), amps = charge * UP.hertz;
        c->carried += charge;
        boost_wake(p, &UP, &c->up);
        if ((c->up.phase != BOOST_CHARGES && amps < MOST_AMPS) || !c->was_up)
>>>>>>> e57e346ac (IP5306 counts the charge of every period: it no longer goes off with a load of 109 mA [skip ci])
            c->shorted = now;
        else if (now - c->shorted >= SHORT_TIME)
            sleep(p, c, "more than 3.5 A for 150 us");
    } else if (c->mode == CHARGES)
        charge_step(p, c);
    else if (c->mode == SLEEPS && c->up.ohms < BOOST_CUT)
        boost_wake(p, &UP, &c->up);
    if (now >= c->tick) {
        watch(p, c);
        c->tick = now + (c->mode == SLEEPS && !c->pressed ? POLL : TICK);
    }
    plan(p, c);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    nh_time now = nh_now(p);
    if (pin != PIN_KEY || c->pressed != high)
        return;
    c->pressed = !high;
    if (c->pressed) {
        c->press = now;
        c->shut = false;
    } else if (!c->shut && now - c->press >= PRESS_TIME && c->mode == SLEEPS)
        step_up(p, c);
    c->tick = now + TICK;
    plan(p, c);
}

const nh_model bank = {
    .name = "bank",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
