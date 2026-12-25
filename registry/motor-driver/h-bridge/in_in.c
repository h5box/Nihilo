/* One full bridge with two inputs: TI DRV8837 (SLVSBA4C), DRV8870 (August 2015), DRV8871
 * (July 2016) Allegro A4950 (revision 4) and L9110S (REV 1.0). The file of each part has its numbers and includes this
 * one.
 *
 * Not in here: the turn-off when the chip is too hot (the check of the ratings tells of that), the
 * slopes of the outputs, the charge pump. */
#include "h_bridge.h"

typedef struct in_in {
    bridge b;
    bool powered, awake;
    nh_time wakes_at, idle_since;
    ignored ignored;
} in_in;

static const char *const WHY[] = {0, "it sleeps"};

static void go_on(nh_part *p, in_in *s) {
    nh_time now = nh_now(p);
    if (!s->powered)
        return;
    bool one = nh_level(p, PIN_IN1), two = nh_level(p, PIN_IN2);
    if (one || two)
        s->idle_since = 0;
    else if (!s->idle_since)
        s->idle_since = now;
#ifdef PIN_NSLEEP
    bool wants = nh_level(p, PIN_NSLEEP), sleeps = !wants;
#elif !defined SLEEP_AFTER
    bool wants = true, sleeps = false;
#else
    bool wants = one || two, sleeps = s->idle_since && now >= s->idle_since + SLEEP_AFTER;
#endif
    if (sleeps && (s->awake || s->wakes_at)) {
        s->awake = false;
        s->wakes_at = 0;
        bridge_off(p, &KIND, &s->b);
        nh_load(p, SUPPLY, ASLEEP);
    } else if (wants && !s->awake && !s->wakes_at) {
        s->wakes_at = now + WAKE;
    } else if (!s->awake && s->wakes_at && now >= s->wakes_at) {
        s->awake = true;
        nh_load(p, SUPPLY, AWAKE);
#ifdef CHECK
        CHECK(p);
#endif
    }
    nh_time told = ignored_ask(p, &s->ignored, one != two, sleeps, WHY);
    if (!s->awake) {
        nh_wake_at(p, s->wakes_at ? s->wakes_at : told);
        return;
    }
    bridge_ask(p, &KIND, &s->b,
               one   ? (two ? BOTH : HIGH)
               : two ? LOW
                     : OFF,
               two   ? (one ? BOTH : HIGH)
               : one ? LOW
                     : OFF);
    nh_time next = bridge_step(p, &KIND, &s->b);
#ifdef SLEEP_AFTER
    if (s->idle_since)
        next = earlier(next, s->idle_since + SLEEP_AFTER);
#endif
    nh_wake_at(p, next);
}

static void power(nh_part *p, void *state, bool on) {
    in_in *s = state;
    *s = (in_in){.powered = on};
    bridge_off(p, &KIND, &s->b);
    if (!on)
        return;
    nh_pull(p, PIN_IN1, NH_LOW);
    nh_pull(p, PIN_IN2, NH_LOW);
#ifdef PIN_NSLEEP
    nh_pull(p, PIN_NSLEEP, NH_LOW);
#endif
    nh_load(p, SUPPLY, ASLEEP);
    go_on(p, s);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    go_on(p, state);
}

const nh_model in_in_model = {
    .name = "h-bridge", .state_size = sizeof(in_in), .power = power, .wake = wake, .edge = edge};
