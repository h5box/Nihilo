/* LM5146: controller of a step-down converter in voltage mode. Typical values of SNVSBV0A.
 *
 * A period begins with the high side. How long that stays closed follows from COMP, which is looked at then: the ramp
 * starts at 0.3 V and has the input voltage over 15 for the whole period. Then the low side closes, and before the next
 * period ILIM tells whether there may be another pulse. */
#include "nh_model.h"

#define VOLTS 0.8
#define DEAD (14 * NH_NS)
#define SHORTEST (40 * NH_NS)
#define LEAST_OFF (140 * NH_NS)
#define SOFT_AMPS 10e-6
#define LIMITED_CYCLES 128
#define PAUSE_CYCLES 8192
/* Section 7.5: the comparator for current that flows back moves away from the 50th period on, and is gone at the
 * 1000th. */
#define RIGID_FROM 50
#define RIGID_AT 1000
#define ZERO_GONE 0.2
#define IDLE NH_MS
#define COMES_UP (20 * NH_US)

typedef enum { SHUT, STANDBY, PULSE, HIGH_ENDS, LOW_BEGINS, FIRST_LOOK, SECOND_LOOK, REST, PERIOD_ENDS, PAUSE } phase;

typedef struct chip {
    uint8_t phase;
    bool good, told_good;
    bool held; /* the low side is closed, or was until the dead time before the period */
    bool much; /* the coil has more current than ILIM allows */
    int cycles, limited, clear;
    double clamp;      /* volts that COMP is taken for at most */
    double first, sag; /* volts at SW at the first look, and what the reference is at */
    double soft;
    nh_time began, looked, period, good_since;
} chip;

static double between(double x, double low, double high) {
    return x < low ? low : x > high ? high : x;
}

static void high_side(nh_part *p, bool on) {
    nh_tune(p, ELEM_H_DOWN_CLOSED, !on);
    nh_tune(p, ELEM_H_UP_CLOSED, on);
}
static void low_side(nh_part *p, bool on) {
    nh_tune(p, ELEM_L_DOWN_CLOSED, !on);
    nh_tune(p, ELEM_L_UP_CLOSED, on);
}

static void soft(nh_part *p, chip *c, double amps) {
    if (amps == c->soft)
        return;
    c->soft = amps;
    nh_tune(p, ELEM_SOFT_AMPS, amps > 0 ? amps : 0);
    nh_tune(p, ELEM_DRAIN_AMPS, amps < 0 ? -amps : 0);
}

static void reference(nh_part *p, chip *c, double volts) {
    double change = volts > c->sag ? volts - c->sag : c->sag - volts;
    if (change < 0.5e-3 && !(volts == VOLTS && c->sag != VOLTS))
        return;
    c->sag = volts;
    nh_tune(p, ELEM_REFERENCE_VOLTS, volts);
}

static void quiet(nh_part *p, chip *c, bool shut) {
    high_side(p, false);
    low_side(p, false);
    soft(p, c, 0);
    reference(p, c, 0);
    nh_tune(p, ELEM_DISCHARGE_CLOSED, 1);
    nh_tune(p, ELEM_LIMIT_AMPS, 0);
    nh_tune(p, ELEM_HYSTERESIS_AMPS, 0);
    nh_tune(p, ELEM_BIAS_VOLTS, shut ? 0 : 7.5);
    nh_tune(p, ELEM_SELF_AMPS, shut ? 13.5e-6 : 1.8e-3);
    nh_drive(p, PIN_PGOOD, NH_LOW);
    c->good = c->told_good = false;
    c->cycles = c->limited = c->clear = 0;
}

static nh_time period(nh_part *p) {
    double at = nh_volts(p, PIN_RT), ohms = at < 0.99 ? 10e3 * at / (1 - at) : 1e6;
    return (nh_time)(1e12 * between(ohms, 5e3, 1e6) / 1e10);
}

static void begin(nh_part *p, chip *c) {
    nh_tune(p, ELEM_DISCHARGE_CLOSED, 0);
    nh_tune(p, ELEM_LIMIT_AMPS, 200e-6);
    c->held = c->much = false;
    soft(p, c, SOFT_AMPS);
    c->period = period(p);
    c->clamp = 0.3;
    c->cycles = c->limited = c->clear = 0;
    c->phase = PULSE;
    nh_wake_at(p, nh_now(p) + c->period);
}

/* PGOOD goes 25 us after FB has left its window or come back into it. */
static void judge(nh_part *p, chip *c, double back) {
    bool good = c->good ? back > 0.92 * VOLTS && back < 1.08 * VOLTS : back > 0.94 * VOLTS && back < 1.05 * VOLTS;
    if (good != c->good) {
        c->good = good;
        c->good_since = nh_now(p);
    }
    if (c->good != c->told_good && nh_now(p) - c->good_since >= 25 * NH_US) {
        c->told_good = c->good;
        nh_drive(p, PIN_PGOOD, c->good ? NH_HIGH : NH_LOW);
    }
}

static void rests(nh_part *p, chip *c) {
    c->phase = PERIOD_ENDS;
    nh_wake_at(p, c->began + c->period - DEAD);
}

static void pulse(nh_part *p, chip *c) {
    double in = nh_volts(p, PIN_VIN), back = nh_volts(p, PIN_FB), slow = nh_volts(p, PIN_SS_TRK);
    double comp = nh_volts(p, PIN_COMP), whole = (double)c->period;
    if (nh_volts(p, PIN_VCC) < 4.67) {
        quiet(p, c, false);
        c->phase = STANDBY;
        nh_wake_at(p, nh_now(p) + COMES_UP);
        return;
    }
    c->began = nh_now(p);
    judge(p, c, back);
    reference(p, c, between(slow, 0, VOLTS));
    soft(p, c, slow > back + 0.125 ? -2e-3 : slow > back + 0.115 ? 0 : SOFT_AMPS);

    /* A coil that has too much waits for the next period with the low side closed. */
    double high = comp + 0.2 + in / 75;
    bool much = c->much, cut = comp > c->clamp;
    if (much)
        c->clamp += (0.3 + in / 150 - c->clamp) / 16;
    else
        c->clamp += (high - c->clamp) / 8;
    if (much || cut) {
        c->limited++;
        c->clear = 0;
    } else if (++c->clear >= 8) {
        c->limited = 0;
    }
    if (c->limited >= LIMITED_CYCLES) {
        quiet(p, c, false);
        c->phase = PAUSE;
        nh_wake_at(p, nh_now(p) + PAUSE_CYCLES * c->period);
        return;
    }
    double wanted = whole * 15 * (between(comp, 0, c->clamp) - 0.3) / (in > 1 ? in : 1);
    if (much || wanted < (double)SHORTEST / 2) {
        c->cycles += c->cycles > 0;
        if (!c->held) {
            rests(p, c);
            return;
        }
        low_side(p, true);
        c->phase = FIRST_LOOK;
        nh_wake_at(p, nh_now(p) + 100 * NH_NS);
        return;
    }
    c->cycles++;
    high_side(p, true);
    c->phase = HIGH_ENDS;
    nh_wake_at(p, c->began + (nh_time)between(wanted, (double)SHORTEST, whole - (double)LEAST_OFF));
}

/* With a shunt the resistor at ILIM does not follow SW up: then 100 uA flow out of it. */
static void high_ends(nh_part *p, chip *c) {
    if (c->cycles == 1 && nh_volts(p, PIN_ILIM) < 0.5)
        nh_tune(p, ELEM_LIMIT_AMPS, 100e-6);
    high_side(p, false);
    c->phase = LOW_BEGINS;
    nh_wake_at(p, nh_now(p) + DEAD);
}

/* Two looks at SW while the low side is closed tell when its current will have ended. */
static void low_begins(nh_part *p, chip *c) {
    low_side(p, true);
    c->held = true;
    nh_time left = c->began + c->period - nh_now(p);
    if ((nh_level(p, PIN_SYNCIN) && c->cycles >= RIGID_AT) || left < 250 * NH_NS) {
        rests(p, c);
        return;
    }
    c->phase = FIRST_LOOK;
    nh_wake_at(p, nh_now(p) + 100 * NH_NS);
}

static double zero(nh_part *p, const chip *c) {
    if (!nh_level(p, PIN_SYNCIN) || c->cycles < RIGID_FROM)
        return 0;
    return ZERO_GONE * (c->cycles - RIGID_FROM) / (RIGID_AT - RIGID_FROM);
}

static void low_ends(nh_part *p, chip *c) {
    low_side(p, false);
    c->held = false;
    rests(p, c);
}

static void look(nh_part *p, chip *c) {
    double at = nh_volts(p, PIN_SW), limit = zero(p, c);
    nh_time now = nh_now(p), end = c->began + c->period - DEAD;
    if (at >= limit) {
        low_ends(p, c);
        return;
    }
    if (c->phase == FIRST_LOOK) {
        c->first = at;
        c->looked = now;
        c->phase = SECOND_LOOK;
        nh_wake_at(p, now + (end - now) / 4);
        return;
    }
    double slope = (at - c->first) / (double)(now - c->looked);
    double left = slope > 0 ? (limit - at) / slope : 1e18;
    if (left >= (double)(end - now)) {
        rests(p, c);
        return;
    }
    c->phase = REST;
    nh_wake_at(p, now + (nh_time)left + 1);
}

static void stands_by(nh_part *p, chip *c) {
    double enable = nh_volts(p, PIN_EN_UVLO);
    bool shut = enable < (c->phase == SHUT ? 0.42 : 0.37);
    if (shut != (c->phase == SHUT)) {
        c->phase = shut ? SHUT : STANDBY;
        quiet(p, c, shut);
    }
    bool ready = nh_volts(p, PIN_VCC) > 4.93;
    if (nh_level(p, PIN_EN_UVLO) && !shut) {
        nh_tune(p, ELEM_HYSTERESIS_AMPS, 10e-6);
        if (ready) {
            begin(p, c);
            return;
        }
    }
    nh_wake_at(p, nh_now(p) + (shut || ready ? IDLE : COMES_UP));
}

static void power(nh_part *p, void *state, bool on) {
    chip *c = state;
    if (!on)
        return;
    c->soft = -1;
    c->sag = -1;
    c->phase = STANDBY;
    quiet(p, c, false);
    nh_wake_at(p, nh_now(p) + COMES_UP);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    switch ((phase)c->phase) {
    case SHUT:
    case STANDBY:
        stands_by(p, c);
        return;
    case PULSE:
        pulse(p, c);
        return;
    case HIGH_ENDS:
        high_ends(p, c);
        return;
    case LOW_BEGINS:
        low_begins(p, c);
        return;
    case FIRST_LOOK:
    case SECOND_LOOK:
        look(p, c);
        return;
    case REST:
        low_ends(p, c);
        return;
    case PERIOD_ENDS:
        /* Section 8.3.10: below ground at ILIM there is no pulse, and the low side stays closed. */
        c->much = c->held && nh_volts(p, PIN_ILIM) < -2e-3;
        if (!c->much)
            low_side(p, false);
        c->phase = PULSE;
        nh_wake_at(p, c->began + c->period);
        return;
    case PAUSE:
        begin(p, c);
        return;
    }
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *c = state;
    if (pin != PIN_EN_UVLO)
        return;
    if (high && c->phase == STANDBY) {
        stands_by(p, c);
    } else if (!high && c->phase > STANDBY) {
        c->phase = STANDBY;
        quiet(p, c, false);
        nh_wake_at(p, nh_now(p) + COMES_UP);
    }
}

const nh_model lm5146 = {
    .name = "lm5146",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
