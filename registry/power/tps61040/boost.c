/* TPS61040: pulses of one height, as many as the output needs. Typical values of SLVS413F. */
#include "nh_model.h"

#define FB_VOLTS 1.233
#define LIMIT 0.4           /* A */
#define DELAY (100 * NH_NS) /* from the limit to the open switch */
#define LONGEST_ON (6 * NH_US - DELAY)
#define SHORTEST_OFF (400 * NH_NS)
#define SOFT_PULSES 256          /* with a quarter of LIMIT, and as many with half of it */
#define QUIET 28e-6              /* A */
#define OFF_AMPS 0.1e-6          /* as the element `self` has it */
#define PULSE_CHARGE 16e-9       /* C out of VIN for each pulse */
#define FIRST_LOOK (20 * NH_NS)  /* after the switch has closed */
#define SECOND_LOOK (40 * NH_NS) /* later: from the two follows when the limit will be reached */
#define SHORTEST_WAIT (100 * NH_NS)
#define LONGEST_WAIT (2 * NH_US)

enum { STOPPED, OPEN, FIRST, SECOND, ENDS };

typedef struct chip {
    uint8_t phase;
    uint16_t pulses;
    nh_time closed; /* when it was the last time, */
    nh_time period; /* and how long after the time before */
    double amps;    /* at the first look */
    double volts;   /* at FB at the last look, */
    nh_time seen;   /* and when that was */
} chip;

static double limit(const chip *c) {
    return c->pulses < SOFT_PULSES ? LIMIT / 4 : c->pulses < 2 * SOFT_PULSES ? LIMIT / 2 : LIMIT;
}

/* What the pulses cost, on the average since the last one. */
static void draw(nh_part *p, const chip *c) {
    nh_time since = nh_now(p) - c->closed;
    double period = (double)(since > c->period ? since : c->period) / (double)NH_S;
    double pulses = c->pulses && period > 0 ? PULSE_CHARGE / period : 0;
    nh_load(p, PIN_VIN, QUIET - OFF_AMPS + pulses);
}

static void open_switch(nh_part *p, chip *c, uint8_t phase) {
    nh_tune(p, ELEM_PASS_CLOSED, 0);
    c->phase = phase;
    c->volts = 0;
    nh_wake_at(p, phase == STOPPED ? NH_NEVER : nh_now(p) + SHORTEST_OFF);
}

static void begin(nh_part *p, chip *c, bool on) {
    c->pulses = 0;
    nh_load(p, PIN_VIN, on ? QUIET - OFF_AMPS : 0);
    open_switch(p, c, on ? OPEN : STOPPED);
}

static void power(nh_part *p, void *state, bool on) {
    begin(p, state, on && nh_level(p, PIN_EN));
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    if (pin == PIN_EN)
        begin(p, state, high);
}

/* Closes the switch, or says when FB may have fallen low enough: half of the time that is left at the present rate. */
static void look_at_output(nh_part *p, chip *c) {
    nh_time now = nh_now(p);
    double volts = nh_volts(p, PIN_FB);
    if (volts < FB_VOLTS) {
        nh_tune(p, ELEM_PASS_CLOSED, 1);
        c->phase = FIRST;
        c->period = now - c->closed;
        draw(p, c);
        c->closed = now;
        nh_wake_at(p, now + FIRST_LOOK);
        return;
    }
    draw(p, c);
    nh_time wait = SHORTEST_WAIT;
    if (c->volts > 0) {
        double fallen = c->volts - volts;
        double left = fallen > 0 ? (volts - FB_VOLTS) / fallen * (double)(now - c->seen) / 2 : (double)LONGEST_WAIT;
        wait = left >= (double)LONGEST_WAIT ? LONGEST_WAIT : (nh_time)left;
        wait = wait < SHORTEST_WAIT ? SHORTEST_WAIT : wait;
    }
    c->volts = volts;
    c->seen = now;
    nh_wake_at(p, now + wait);
}

static void wake(nh_part *p, void *state) {
    chip *c = state;
    nh_time now = nh_now(p);
    switch (c->phase) {
    case OPEN:
        look_at_output(p, c);
        break;
    case FIRST:
        c->amps = nh_amps(p, ELEMENT_SENSE);
        c->phase = SECOND;
        nh_wake_at(p, now + SECOND_LOOK);
        break;
    case SECOND: {
        double amps = nh_amps(p, ELEMENT_SENSE), rate = (amps - c->amps) / (double)SECOND_LOOK;
        /* From now; before now when the switch closed with nearly as much in the coil. */
        double left = rate > 0 ? (limit(c) - amps) / rate : (double)LONGEST_ON;
        nh_time end = c->closed + LONGEST_ON;
        if (left < -(double)(now - c->closed))
            end = c->closed;
        else if (left < (double)(end - now))
            end = left < 0 ? now - (nh_time)-left : now + (nh_time)left;
        c->phase = ENDS;
        nh_wake_at(p, end + DELAY);
        break;
    }
    case ENDS:
        c->pulses += c->pulses < 2 * SOFT_PULSES;
        open_switch(p, c, OPEN);
        break;
    }
}

const nh_model boost = {
    .name = "boost",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
