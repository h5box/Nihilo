/* TI DRV8313 after its datasheet ZHCSAD6A, revised November 2012.
 *
 * The outputs follow the inputs after 400 ns, the middle of what the switching characteristics
 * allow for t5. Not in here: the current that each transistor holds during the 5 us before it is
 * turned off, the slopes of the outputs, how much the charge pump gives, the shutdown when the chip is
 * too hot (the check of the ratings tells of that). Without a pump the upper transistors do not close: the data
 * sheet names no protection for that, and their gates have no other source. */
#include "phases.h"

#include "model/flying/flying.h"

#define WAKES NH_MS /* approximately, says the section on nSLEEP */
#define COMPARES (2 * NH_US)

static const leg LEGS[PHASES] = {{ELEM_H1_CLOSED, ELEM_L1_CLOSED, PIN_OUT1, PIN_PGND1},
                                 {ELEM_H2_CLOSED, ELEM_L2_CLOSED, PIN_OUT2, PIN_PGND2},
                                 {ELEM_H3_CLOSED, ELEM_L3_CLOSED, PIN_OUT3, PIN_PGND3}};
static const guard GUARD = {.delay = 400 * NH_NS, .dead = 90 * NH_NS, .deglitch = 5 * NH_US, .trip = 3};
static const int IN[PHASES] = {PIN_IN1, PIN_IN2, PIN_IN3}, EN[PHASES] = {PIN_EN1, PIN_EN2, PIN_EN3};

typedef struct drv {
    phases phases;
    bool awake;
    nh_time ready_at; /* or NH_NEVER, asleep */
    bool tripped[PHASES];
    flying flying;
    ignored ignored;
} drv;

static const char *const WHY[] = {0, "nSLEEP is low", "nRESET is low", "EN1 to EN3 are low",
                                  "an overcurrent is latched, until nRESET goes low"};

static nh_time ignores(nh_part *p, drv *d) {
    bool asks = false, enabled = false, tripped = false;
    for (int k = 0; k < PHASES; k++) {
        asks |= nh_level(p, IN[k]);
        enabled |= nh_level(p, EN[k]);
        tripped |= d->tripped[k];
    }
    unsigned why = !nh_level(p, PIN_NSLEEP) ? 1 : !nh_level(p, PIN_NRESET) ? 2 : !enabled ? 3 : tripped ? 4 : 0;
    return ignored_ask(p, &d->ignored, asks, why, WHY);
}

static void quiet(nh_part *p, drv *d) {
    phases_off(p, LEGS, &d->phases);
    for (int k = 0; k < PHASES; k++)
        d->tripped[k] = false;
}

static void go_on(nh_part *p, drv *d) {
    nh_time now = nh_now(p), next, looks = NH_NEVER;
    bool on = nh_level(p, PIN_NSLEEP);
    if (on && d->ready_at == NH_NEVER) {
        d->ready_at = now + WAKES;
        flying_begin(p, &d->flying, ELEM_LIFT_VOLTS);
        nh_load(p, PIN_VM, 1e-3);
    } else if (!on && d->ready_at != NH_NEVER) {
        quiet(p, d);
        d->awake = false;
        d->ready_at = NH_NEVER;
        nh_tune(p, ELEM_PUMP_VOLTS, 0);
        flying_end(p, &d->flying, ELEM_LIFT_VOLTS);
        nh_load(p, PIN_VM, 0.5e-3);
    }
    if (d->flying.at != FLYING_DONE) {
        looks = flying_look(p, &d->flying, ELEM_LIFT_VOLTS, PIN_CP2, "CP1 and CP2");
        if (d->flying.good)
            nh_tune(p, ELEM_PUMP_VOLTS, 10);
    }
    d->awake = on && now >= d->ready_at;
    if (!d->awake) {
        nh_drive(p, PIN_NFAULT, NH_HIGH);
        nh_drive(p, PIN_NCOMPO, NH_HIGH);
        nh_wake_at(p, earlier(earlier(looks, d->ready_at), ignores(p, d)));
        return;
    }
    bool resets = !nh_level(p, PIN_NRESET), fault = false;
    uint8_t want[PHASES];
    if (resets) {
        quiet(p, d);
    } else {
        for (int k = 0; k < PHASES; k++)
            want[k] = !nh_level(p, EN[k]) ? OPEN : nh_level(p, IN[k]) ? HIGH : LOW;
        phases_ask(p, &GUARD, &d->phases, want);
    }
    phases_arrive(p, &d->phases);
    next = phases_watch(p, LEGS, &GUARD, &d->phases, PIN_VM);
    for (int k = 0; k < PHASES; k++) {
        if (d->phases.over >> 2 * k & 3 && !d->tripped[k]) {
            nh_note(p, "overcurrent: %.1f A at OUT%d, off until nRESET goes low", d->phases.amps[k], k + 1);
            d->tripped[k] = true;
        }
        fault |= d->tripped[k];
        want[k] = d->tripped[k] || (d->phases.asked[k] == HIGH && !d->flying.good) ? OPEN : d->phases.asked[k];
    }
    next = earlier(next, phases_move(p, LEGS, &GUARD, &d->phases, want));
    nh_drive(p, PIN_NFAULT, fault ? NH_LOW : NH_HIGH);
    nh_drive(p, PIN_NCOMPO, nh_volts(p, PIN_COMPP) < nh_volts(p, PIN_COMPN) ? NH_LOW : NH_HIGH);
    nh_wake_at(p, earlier(earlier(next, ignores(p, d)), now + COMPARES));
}

static void power(nh_part *p, void *state, bool on) {
    drv *d = state;
    *d = (drv){.ready_at = NH_NEVER};
    quiet(p, d);
    nh_tune(p, ELEM_PUMP_VOLTS, 0);
    nh_tune(p, ELEM_LIFT_VOLTS, 0);
    if (!on)
        return;
    static const int DOWN[] = {PIN_NRESET, PIN_NSLEEP, PIN_EN1, PIN_IN1, PIN_EN2, PIN_IN2, PIN_EN3, PIN_IN3};
    for (unsigned i = 0; i < sizeof DOWN / sizeof *DOWN; i++)
        nh_pull(p, DOWN[i], NH_LOW);
    nh_load(p, PIN_VM, 0.5e-3);
    go_on(p, d);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)pin, (void)high;
    go_on(p, state);
}

const nh_model drv8313_model = {
    .name = "drv8313", .state_size = sizeof(drv), .power = power, .wake = wake, .edge = edge};
