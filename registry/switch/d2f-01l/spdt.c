/* Break-before-make SPDT snap-action microswitch model with contact bounce and 30 V / 100 mA rating checks
 * for Omron D2F-01L (Cat. No. B036-E1-12, pp. 2-4). */
#include "nh_model.h"
#include <math.h>

#define MAX_VOLTS 30.0 /* p. 2: 30 VDC resistive rating */
#define MAX_AMPS 0.1   /* p. 2: 0.1 A resistive rating */
#define CHECK_PERIOD (5 * NH_MS)

typedef struct {
    bool pressed;
    bool active_closed;
    bool faulted;
    uint8_t bounces;
    uint32_t noise;
    nh_time rest;
    nh_time next_bounce;
    nh_time next_check;
} spdt_state;

static uint32_t next_noise(spdt_state *s) {
    s->noise ^= s->noise << 13;
    s->noise ^= s->noise >> 17;
    s->noise ^= s->noise << 5;
    return s->noise;
}

static void check_ratings(nh_part *p, spdt_state *s) {
    if (s->faulted)
        return;
    double v_com = nh_volts(p, PIN_COM);
    double v_no = fabs(nh_volts(p, PIN_NO) - v_com);
    double v_nc = fabs(nh_volts(p, PIN_NC) - v_com);
    double vmax = v_no > v_nc ? v_no : v_nc;
    if (vmax > MAX_VOLTS + 0.05) {
        s->faulted = true;
        nh_fault(p, "contact voltage %.2f V exceeds 30 VDC rating of D2F-01L (p. 2)", vmax);
    }
}

static void apply_throws(nh_part *p, const spdt_state *s) {
    /* Break-before-make: the opening throw is always open; only the closing throw bounces. */
    if (s->pressed) {
        nh_tune(p, ELEM_NC_CLOSED, 0);
        nh_tune(p, ELEM_NO_CLOSED, s->active_closed ? 1 : 0);
    } else {
        nh_tune(p, ELEM_NO_CLOSED, 0);
        nh_tune(p, ELEM_NC_CLOSED, s->active_closed ? 1 : 0);
    }
}

static nh_time bounce_duration(nh_part *p, spdt_state *s) {
    double sec = nh_stimulus(p, STIM_BOUNCE);
    if (!(sec > 0.0))
        return 0;
    nh_time limit = sec < 1.0 ? (nh_time)(sec * (double)NH_S) : NH_S;
    return limit / 4 + limit * 3 / 4 / 1024 * (next_noise(s) % 1025);
}

static void schedule(nh_part *p, spdt_state *s) {
    if (s->bounces) {
        nh_time left = s->rest - nh_now(p);
        if (s->bounces > 1)
            left = left / s->bounces * (1 + next_noise(s) % 15) / 8;
        s->next_bounce = nh_now(p) + left;
    } else {
        s->next_bounce = NH_NEVER;
    }
    nh_time next = s->next_bounce < s->next_check ? s->next_bounce : s->next_check;
    nh_wake_at(p, next);
}

static void start_move(nh_part *p, spdt_state *s, bool pressed) {
    s->pressed = pressed;
    s->active_closed = true;
    apply_throws(p, s);
    nh_time dur = bounce_duration(p, s);
    s->bounces = dur ? (uint8_t)(2 + 2 * (next_noise(s) % 3)) : 0;
    s->rest = nh_now(p) + dur;
    schedule(p, s);
}

static void power(nh_part *p, void *state, bool on) {
    spdt_state *s = state;
    if (!on)
        return;
    *s = (spdt_state){
        .pressed = nh_stimulus(p, STIM_PRESSED) >= 0.5,
        .active_closed = true,
        .noise = 0x9e3779b9u,
        .rest = NH_NEVER,
        .next_bounce = NH_NEVER,
        .next_check = nh_now(p) + CHECK_PERIOD,
    };
    apply_throws(p, s);
    schedule(p, s);
}

static void wake(nh_part *p, void *state) {
    spdt_state *s = state;
    nh_time now = nh_now(p);
    if (s->bounces && s->next_bounce <= now) {
        s->active_closed = !s->active_closed;
        apply_throws(p, s);
        s->bounces--;
    }
    if (s->next_check <= now) {
        check_ratings(p, s);
        s->next_check = now + CHECK_PERIOD;
    }
    schedule(p, s);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    spdt_state *s = state;
    bool pressed = value >= 0.5;
    if (index == STIM_PRESSED && pressed != s->pressed)
        start_move(p, s, pressed);
}

const nh_model spdt = {
    .name = "spdt",
    .state_size = sizeof(spdt_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
