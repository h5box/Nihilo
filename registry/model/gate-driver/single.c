/* A driver of one gate: the output is high while INP is high, and INN low or EN high where it has one of them,
 * each edge late by `on` or `off`. A pulse that is shorter than that does not reach the output. Without a supply the
 * output is held low as firmly as with one. The part has these params: on, off     time      from an input to the
 * output, turning on and off standby     current   of the supply and two switches, `up` and `down`. */
#include "nh_model.h"

#ifdef PIN_VCC
#define SUPPLY PIN_VCC
#else
#define SUPPLY PIN_VDD
#endif

/* The input that lets INP through, and its level for that; open it does. */
#ifdef PIN_INN
#define GATE PIN_INN
#define LETS false
#elif defined PIN_EN
#define GATE PIN_EN
#define LETS true
#endif

typedef struct single {
    bool powered, asked, is;
    nh_time due;
} single;

static void put(nh_part *p, single *s, bool high) {
    s->is = high;
    nh_tune(p, ELEM_UP_CLOSED, high);
    nh_tune(p, ELEM_DOWN_CLOSED, !high);
}

static void go_on(nh_part *p, single *s) {
    if (!s->powered)
        return;
    bool asks = nh_level(p, PIN_INP);
#ifdef GATE
    asks = asks && nh_level(p, GATE) == LETS;
#endif
    nh_time now = nh_now(p);
    if (asks != s->asked) {
        s->asked = asks;
        s->due = now + (nh_time)(nh_param(p, asks ? PARAM_ON : PARAM_OFF) * (double)NH_S);
    }
    if (s->is != s->asked && now >= s->due)
        put(p, s, s->asked);
    nh_wake_at(p, s->is != s->asked ? s->due : NH_NEVER);
}

static void power(nh_part *p, void *state, bool on) {
    single *s = state;
    *s = (single){.powered = on};
    put(p, s, false);
    if (!on)
        return;
    nh_load(p, SUPPLY, nh_param(p, PARAM_STANDBY));
    nh_pull(p, PIN_INP, NH_LOW);
#ifdef GATE
    nh_pull(p, GATE, NH_HIGH);
#endif
    go_on(p, s);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    go_on(p, state);
}

const nh_model single_model = {
    .name = "single-gate-driver", .state_size = sizeof(single), .power = power, .wake = wake, .edge = edge};
