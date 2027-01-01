/* A D flip-flop with set and reset that are low when they act, table 8-1 of SCES794G.
 *
 * Both low: both outputs high, and nobody knows what stays when both let go at once. Here the bit that was there
 * before stays, and the report says so. */
#include "nh_model.h"

typedef struct flop {
    bool bit;   /* what it remembers */
    bool q, nq; /* as the outputs show them */
    bool next_q, next_nq;
    bool both;         /* PRE and CLR are low together */
    nh_time due;       /* when the outputs follow, or NH_NEVER */
    nh_time d_moved;   /* when D changed last */
    nh_time low_since; /* PRE or CLR, or NH_NEVER */
    nh_time clk_moved;
    nh_time both_until; /* when the first of two that were low together let go, or NH_NEVER */
} flop;

static nh_time ps(double seconds) {
    return (nh_time)(seconds * 1e12 + 0.5);
}

static nh_time delay(nh_part *p) {
    double fast_at = 1 / nh_param(p, PARAM_DELAY_AT), slow_at = 1 / nh_param(p, PARAM_SLOW_AT);
    double share = (1 / nh_volts(p, PIN_VCC) - fast_at) / (slow_at - fast_at), fast = nh_param(p, PARAM_DELAY);
    share = share < 0 ? 0 : share > 1 ? 1 : share;
    return ps(fast + (nh_param(p, PARAM_SLOW) - fast) * share);
}

/* What the pins ask for now. */
static void settle(nh_part *p, flop *s) {
    bool set = !nh_level(p, PIN_PRE), clear = !nh_level(p, PIN_CLR);
    if (set != clear)
        s->bit = set;
    s->both = set && clear;
    s->next_q = s->both || s->bit;
    s->next_nq = s->both || !s->bit;
}

static void show(nh_part *p, flop *s) {
    s->due = NH_NEVER;
    s->q = s->next_q;
    s->nq = s->next_nq;
    nh_drive(p, PIN_Q, s->q ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_NQ, s->nq ? NH_HIGH : NH_LOW);
}

static void power(nh_part *p, void *state, bool on) {
    flop *s = state;
    if (!on)
        return;
    nh_load(p, PIN_VCC, 10e-6); /* page 6, the most at rest */
    s->bit = nh_stimulus(p, STIM_WAKES_HIGH) >= 0.5;
    s->d_moved = s->clk_moved = nh_now(p) - NH_S;
    s->low_since = s->both_until = NH_NEVER;
    settle(p, s);
    show(p, s);
    nh_wake_at(p, NH_NEVER);
}

static void wake(nh_part *p, void *state) {
    show(p, state);
    nh_wake_at(p, NH_NEVER);
}

static void clock(nh_part *p, flop *s) {
    bool d = nh_level(p, PIN_D);
    if (!nh_level(p, PIN_PRE) || !nh_level(p, PIN_CLR))
        return;
    if (d != s->bit && nh_now(p) - s->d_moved < ps(nh_param(p, PARAM_SETUP)))
        nh_note_once(
            p,
            "D changes %.1f ns before CLK rises and has to stand for %.1f ns: nobody knows which of the two it takes",
            (double)(nh_now(p) - s->d_moved) / 1e3, nh_param(p, PARAM_SETUP) * 1e9);
    s->bit = d;
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    flop *s = state;
    nh_time now = nh_now(p), shortest = ps(nh_param(p, PARAM_SHORTEST));
    if (pin == PIN_D) {
        s->d_moved = now;
        return;
    }
    if (pin == PIN_CLK) {
        if (now - s->clk_moved < shortest)
            nh_note_once(p, "CLK stays for %.1f ns only; it needs %.1f ns", (double)(now - s->clk_moved) / 1e3,
                         (double)shortest / 1e3);
        s->clk_moved = now;
        if (high)
            clock(p, s);
    } else if (!high) {
        s->low_since = now;
    } else {
        if (s->low_since != NH_NEVER && now - s->low_since < shortest)
            nh_note_once(p, "%s is low for %.1f ns only; it needs %.1f ns", pin == PIN_PRE ? "PRE" : "CLR",
                         (double)(now - s->low_since) / 1e3, (double)shortest / 1e3);
        if (s->both)
            s->both_until = now;
        if (s->both_until != NH_NEVER && now - s->both_until < shortest && nh_level(p, PIN_PRE) && nh_level(p, PIN_CLR))
            nh_note_once(p, "PRE and CLR let go at once after both were low: nobody knows what Q is then");
    }
    settle(p, s);
    if (s->next_q != s->q || s->next_nq != s->nq)
        s->due = now + delay(p);
    else
        s->due = NH_NEVER;
    nh_wake_at(p, s->due);
}

const nh_model flip_flop = {
    .name = "flip_flop",
    .state_size = sizeof(flop),
    .power = power,
    .wake = wake,
    .edge = edge,
};
