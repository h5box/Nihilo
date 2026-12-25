/* A pulse is a step: Allegro A4988 (revision 5) and TI DRV8825 (SLVSA73F). The file of each part has
 * its numbers and includes this one.
 *
 * The position in the electrical turn counts in 32nds of a full step; the currents are its cosine
 * and sine, as the tables of the datasheets have them.
 *
 * Not in here: the turn-off when the chip is too hot (the check of the ratings tells of that), the
 * slopes of the outputs, how much the charge pump gives. Without its capacitor all outputs stay open: the
 * A4988 says so, and in the DRV8825 the gates of the upper transistors have no other source. */
#include "model/flying/flying.h"
#include "model/ignored/ignored.h"
#include "nh_math.h"
#include "winding.h"

enum { TURN = 128, HOME = 16 };

typedef struct chip {
    winding w[2];
    double target[2];
    bool falls[2]; /* the last step made this current smaller */
    bool powered, awake, step, told;
    int at, size;
    nh_time wakes_at, stepped, turned;
    flying flying;
    ignored ignored;
} chip;

static const char *const WHY[] = {0,
                                  "it slept",
                                  "its reset was low",
                                  "it was disabled",
                                  "it was off after a short circuit",
                                  "its charge pump had no capacitor"};

/* A place in WHY. */
static unsigned rests(nh_part *p, const chip *s) {
    return !nh_level(p, PIN_AWAKE)                            ? 1
           : !nh_level(p, PIN_CLEAR)                          ? 2
           : nh_level(p, PIN_OFF)                             ? 3
           : s->awake && (s->w[0].shorted || s->w[1].shorted) ? 4
           : s->awake && !s->flying.good                      ? 5
                                                              : 0;
}

static void aim(chip *s) {
    for (int i = 0; i < 2; i++) {
        double angle = 2 * 3.14159265358979 * s->at / TURN;
        double share = round((i ? nh_sin(angle) : nh_cos(angle)) / GRAIN) * GRAIN;
        s->falls[i] = fabs(share) < fabs(s->target[i]);
        s->target[i] = share;
    }
}

static void home(chip *s) {
    s->at = HOME;
    s->size = TURN / 4;
    aim(s);
    s->falls[0] = s->falls[1] = true;
}

/* To the next place that the step size knows. Full steps stand at odd multiples of 45 degrees. */
static void advance(chip *s, bool forward, int size) {
    int first = size == TURN / 4 ? HOME : 0, from = s->at - first + TURN;
    s->at = ((forward ? from / size + 1 : (from + size - 1) / size - 1) * size + first) % TURN;
    s->size = size;
    aim(s);
}

static void too_short(nh_part *p, chip *s, const char *what, nh_time was, nh_time least) {
    if (was >= least || s->told || !s->awake)
        return;
    s->told = true;
    nh_fault(p, "%s for %.2f us, and the chip needs %.2f us: it may miss the step", what, (double)was / NH_US,
             (double)least / NH_US);
}

static void go_on(nh_part *p, chip *s) {
    nh_time now = nh_now(p), next = NH_NEVER;
    if (!s->powered)
        return;
    if (!nh_level(p, PIN_AWAKE)) {
        if (s->awake || s->wakes_at) {
            rails(p, false);
            nh_tune(p, ELEM_PUMP_VOLTS, 0);
            flying_end(p, &s->flying, ELEM_LIFT_VOLTS);
            home(s);
        }
        s->awake = false;
        s->wakes_at = 0;
    } else if (!s->awake && !s->wakes_at) {
        rails(p, true);
        flying_begin(p, &s->flying, ELEM_LIFT_VOLTS);
        s->wakes_at = now + WAKE;
    }
    if (s->wakes_at && now >= s->wakes_at) {
        s->wakes_at = 0;
        s->awake = true;
    }
    if (s->wakes_at)
        next = s->wakes_at;
    if (s->flying.at != FLYING_DONE) {
        next = earlier(next, flying_look(p, &s->flying, ELEM_LIFT_VOLTS, PIN_CP2, "CP1 and CP2"));
        if (s->flying.good)
            nh_tune(p, ELEM_PUMP_VOLTS, PUMP);
    }
    bool runs = nh_level(p, PIN_AWAKE), clear = nh_level(p, PIN_CLEAR);
    if (!clear && (s->at != HOME || !s->falls[0] || !s->falls[1]))
        home(s);
    bool on = runs && clear && s->flying.good && !nh_level(p, PIN_OFF);
    for (int i = 0; i < 2; i++) {
        if (on)
            next = earlier(next, winding_step(p, &KIND, &s->w[i], i, s->target[i], limit(p, i),
                                              decay(p, s->falls[i], s->size), time_off(p)));
        else if (s->w[i].is[0] || s->w[i].is[1] || (s->w[i].shorted && !(AFTER_SHORT)))
            winding_off(p, &KIND, &s->w[i], i);
    }
    TELL(p, s->at == HOME, s->w[0].shorted || s->w[1].shorted);
    nh_wake_at(p, earlier(next, ignored_steps(p, &s->ignored, WHY)));
}

static void power(nh_part *p, void *state, bool on) {
    chip *s = state;
    static const int DOWN[] = {PULLED_DOWN};
    for (unsigned i = 0; i < sizeof DOWN / sizeof *DOWN; i++)
        nh_pull(p, DOWN[i], NH_LOW);
    *s = (chip){.powered = on, .stepped = nh_now(p), .step = on && nh_level(p, PIN_STEP)};
    home(s);
    for (int i = 0; i < 2; i++)
        winding_off(p, &KIND, &s->w[i], i);
    rails(p, false);
    nh_tune(p, ELEM_PUMP_VOLTS, 0);
    flying_end(p, &s->flying, ELEM_LIFT_VOLTS);
    go_on(p, s);
}

static void wake(nh_part *p, void *state) {
    go_on(p, state);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    chip *s = state;
    nh_time now = nh_now(p);
    if (pin == PIN_STEP && high != s->step) {
        too_short(p, s, high ? "STEP was low" : "STEP was high", now - s->stepped, PULSE);
        s->step = high;
        s->stepped = now;
        bool listens = nh_level(p, PIN_CLEAR) && (STEPS_WHEN_OFF || !nh_level(p, PIN_OFF));
        if (high)
            ignored_step(p, &s->ignored, rests(p, s));
        if (high && listens && s->awake) {
            too_short(p, s, "DIR stood", now - s->turned, SETUP);
            advance(s, nh_level(p, PIN_DIR), step_size(p));
        } else if (high && listens && s->wakes_at && !s->told) {
            s->told = true;
            nh_fault(p, "a step came %.2f ms too early after the sleep: the chip takes none before %.1f ms",
                     (double)(s->wakes_at - now) / NH_MS, (double)WAKE / NH_MS);
        }
    }
    if (pin == PIN_DIR)
        s->turned = now;
    go_on(p, s);
}

const nh_model step_dir_model = {
    .name = "step-dir", .state_size = sizeof(chip), .power = power, .wake = wake, .edge = edge};
