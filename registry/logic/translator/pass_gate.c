/* TXS0102, TXS0104E, TXS0108E: a transistor between both sides that conducts while one of them is low, a
 * pull-up on each side, and a strong push of 30 ns when a line rises. Nobody decides about the
 * direction, so it suits open drains, but nothing that pulls a line down with more than about
 * 50 kohm: high is only held by the pull-ups.
 *
 * It expects switches `pass1`, `pass2` .. between A1 and B1, A2 and B2 .. in `model`; the pins are
 * `bidir` with `pull` for the pull-up and `drive` for the push. Columns: `delay` of a falling edge,
 * `off` from OE to the release, `quiet` the current from each supply.
 *
 * Left out: that the pull-ups of the TXS0108E have 40 kohm while a line is low (they are off here),
 * that it pushes falling edges, too, and what the changes take from the supplies. */
#include "ports.h"

#define PUSH (30 * NH_NS)
/* From OE until the push works. */
#define ENABLE (200 * NH_NS)
/* VCCA above VCCB is allowed while both rise, not for ever. */
#define REVERSED 0.1

static const int pass[PAIRS] = {
    ELEM_PASS1_CLOSED, ELEM_PASS2_CLOSED,
#ifdef PIN_A3
    ELEM_PASS3_CLOSED, ELEM_PASS4_CLOSED,
#endif
#ifdef PIN_A8
    ELEM_PASS5_CLOSED, ELEM_PASS6_CLOSED, ELEM_PASS7_CLOSED, ELEM_PASS8_CLOSED,
#endif
};

typedef struct translator {
    nh_time close[PAIRS]; /* NH_NEVER: nothing is on its way */
    nh_time pushed[PAIRS];
    nh_time turn, look;
    bool closed[PAIRS];
    bool on, next, other, reversed;
} translator;

static void ask(nh_part *p, const translator *s) {
    nh_time next = s->turn < s->look ? s->turn : s->look;
    for (int i = 0; i < PAIRS; i++) {
        next = s->close[i] < next ? s->close[i] : next;
        next = s->pushed[i] < next ? s->pushed[i] : next;
    }
    nh_wake_at(p, next);
}

static void pull(nh_part *p, int i, nh_out to) {
    nh_pull(p, pairs[i].a, to);
    nh_pull(p, pairs[i].b, to);
}

static void set_pass(nh_part *p, translator *s, int i, bool closed) {
    s->close[i] = NH_NEVER;
    if (s->closed[i] != closed)
        nh_tune(p, pass[i], closed);
    s->closed[i] = closed;
}

static bool low(nh_part *p, int i) {
    return !nh_level(p, pairs[i].a) || !nh_level(p, pairs[i].b);
}

static void let_go(nh_part *p, int i) {
    nh_drive(p, pairs[i].a, NH_Z);
    nh_drive(p, pairs[i].b, NH_Z);
}

static void switch_to(nh_part *p, translator *s, bool on) {
    s->on = on;
    s->turn = NH_NEVER;
    for (int i = 0; i < PAIRS; i++) {
        let_go(p, i);
        s->pushed[i] = NH_NEVER;
        pull(p, i, on ? NH_HIGH : NH_Z);
        set_pass(p, s, i, on && low(p, i));
    }
}

static void look(nh_part *p, translator *s) {
    double a = nh_volts(p, PIN_VCCA), b = nh_volts(p, PIN_VCCB);
    bool other = b >= OTHER_SUPPLY_ON, reversed = other && a > b + REVERSED;
    if (reversed && s->reversed)
        nh_fault(p, "VCCA has %.1f V and VCCB only %.1f V: VCCA must not be higher", a, b);
    s->reversed = reversed;
    s->other = other;
    nh_load(p, PIN_VCCA, nh_param(p, PARAM_QUIET));
    nh_load(p, PIN_VCCB, other ? nh_param(p, PARAM_QUIET) : 0);
    s->look = nh_now(p) + (other ? LOOK_WHILE_ON : LOOK_WHILE_OFF);
}

/* Turns on or off if OE or the other supply asks for it. */
static void decide(nh_part *p, translator *s) {
    bool next = s->other && nh_level(p, PIN_OE);
    if (next == s->next)
        return;
    s->next = next;
    s->turn = next == s->on ? NH_NEVER : nh_now(p) + (next ? ENABLE : ticks(nh_param(p, PARAM_OFF)));
}

static void power(nh_part *p, void *state, bool on) {
    translator *s = state;
    if (!on)
        return;
    look(p, s);
    s->next = s->other && nh_level(p, PIN_OE);
    /* The runtime has opened the switches. */
    switch_to(p, s, s->next);
    ask(p, s);
}

static void wake(nh_part *p, void *state) {
    translator *s = state;
    nh_time now = nh_now(p);
    if (s->look <= now) {
        look(p, s);
        decide(p, s);
    }
    if (s->turn <= now)
        switch_to(p, s, s->next);
    for (int i = 0; i < PAIRS; i++) {
        if (s->close[i] <= now)
            set_pass(p, s, i, true);
        if (s->pushed[i] <= now) {
            s->pushed[i] = NH_NEVER;
            let_go(p, i);
            /* Somebody pulls the line down. */
            set_pass(p, s, i, low(p, i));
        }
    }
    ask(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    translator *s = state;
    if (pin == PIN_OE)
        decide(p, s);
    for (int i = 0; i < PAIRS && s->on; i++) {
        if (pin != pairs[i].a && pin != pairs[i].b)
            continue;
        if (!high && s->pushed[i] == NH_NEVER && !s->closed[i]) {
            s->close[i] = nh_now(p) + ticks(nh_param(p, PARAM_DELAY));
        } else if (high && s->closed[i]) {
            set_pass(p, s, i, false);
            nh_drive(p, pairs[i].a, NH_HIGH);
            nh_drive(p, pairs[i].b, NH_HIGH);
            s->pushed[i] = nh_now(p) + PUSH;
        } else if (high && !low(p, i)) {
            s->close[i] = NH_NEVER;
        }
    }
    ask(p, s);
}

const nh_model pass_gate = {
    .name = "pass_gate",
    .state_size = sizeof(translator),
    .power = power,
    .wake = wake,
    .edge = edge,
};
