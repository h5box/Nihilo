/* TXB0104: a weak buffer in each direction that anybody outside can overrule, and a strong push of
 * 10 ns whenever a line changes. It follows whoever changed a line last, so both sides have to be
 * driven by outputs that win against 4 kohm. Not for open drains with their pull-ups.
 *
 * The pins are `bidir` with `pull` for the weak buffer and `drive` for the push. Columns: `delay`,
 * `on` and `off` from OE, `quiet` the current from each supply.
 *
 * Left out: what the changes take from the supplies. */
#include "ports.h"

#define PUSH (10 * NH_NS)
#define REVERSED 0.1

typedef struct translator {
    nh_time due[PAIRS]; /* NH_NEVER: nothing is on its way */
    nh_time pushed[PAIRS];
    nh_time turn, look;
    bool level[PAIRS];
    bool on, next, other, reversed;
} translator;

static void ask(nh_part *p, const translator *s) {
    nh_time next = s->turn < s->look ? s->turn : s->look;
    for (int i = 0; i < PAIRS; i++) {
        next = s->due[i] < next ? s->due[i] : next;
        next = s->pushed[i] < next ? s->pushed[i] : next;
    }
    nh_wake_at(p, next);
}

static void hold(nh_part *p, int i, nh_out weak, nh_out strong) {
    nh_pull(p, pairs[i].a, weak);
    nh_pull(p, pairs[i].b, weak);
    nh_drive(p, pairs[i].a, strong);
    nh_drive(p, pairs[i].b, strong);
}

static void follow(nh_part *p, translator *s, int i) {
    nh_out level = s->level[i] ? NH_HIGH : NH_LOW;
    s->due[i] = NH_NEVER;
    s->pushed[i] = nh_now(p) + PUSH;
    hold(p, i, level, level);
}

static void switch_to(nh_part *p, translator *s, bool on) {
    s->on = on;
    s->turn = NH_NEVER;
    for (int i = 0; i < PAIRS; i++) {
        s->due[i] = s->pushed[i] = NH_NEVER;
        s->level[i] = nh_level(p, pairs[i].a) || nh_level(p, pairs[i].b);
        hold(p, i, !on ? NH_Z : s->level[i] ? NH_HIGH : NH_LOW, NH_Z);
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

static void decide(nh_part *p, translator *s) {
    bool next = s->other && nh_level(p, PIN_OE);
    if (next == s->next)
        return;
    s->next = next;
    s->turn = next == s->on ? NH_NEVER : nh_now(p) + ticks(nh_param(p, next ? PARAM_ON : PARAM_OFF));
}

static void power(nh_part *p, void *state, bool on) {
    translator *s = state;
    if (!on)
        return;
    look(p, s);
    s->next = s->other && nh_level(p, PIN_OE);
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
        if (s->due[i] <= now) {
            s->level[i] = !s->level[i];
            follow(p, s, i);
        } else if (s->pushed[i] <= now) {
            s->pushed[i] = NH_NEVER;
            hold(p, i, s->level[i] ? NH_HIGH : NH_LOW, NH_Z);
            /* Somebody has changed it meanwhile. */
            if (nh_level(p, pairs[i].a) != s->level[i] || nh_level(p, pairs[i].b) != s->level[i])
                s->due[i] = now + ticks(nh_param(p, PARAM_DELAY));
        }
    }
    ask(p, s);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    translator *s = state;
    if (pin == PIN_OE)
        decide(p, s);
    for (int i = 0; i < PAIRS && s->on; i++) {
        if ((pin != pairs[i].a && pin != pairs[i].b) || s->pushed[i] != NH_NEVER)
            continue;
        if (high != s->level[i] && s->due[i] == NH_NEVER)
            s->due[i] = nh_now(p) + ticks(nh_param(p, PARAM_DELAY));
        else if (high == s->level[i])
            s->due[i] = NH_NEVER; /* too short */
    }
    ask(p, s);
}

const nh_model weak_buffer = {
    .name = "weak_buffer",
    .state_size = sizeof(translator),
    .power = power,
    .wake = wake,
    .edge = edge,
};
