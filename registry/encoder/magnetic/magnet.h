/* What all chips have in common that read the angle of a magnet above them.
 *
 * The shaft is turned by two stimuli: `angle` puts it somewhere, `speed` keeps it going.
 * Both count counter-clockwise, seen from above the chip. An angle that a chip tells is
 * wrong by three things: the piece itself, up to the limit of its datasheet; a magnet beside
 * the axis; noise. */
#ifndef MAGNET_H
#define MAGNET_H

#include "nh_math.h"
#include "nh_model.h"
#include <math.h>

#define TURN 6.283185307179586

typedef struct magnet {
    double turns; /* at `since`, counted on over full turns */
    double hertz;
    nh_time since;
    uint64_t dice;
} magnet;

static inline double magnet_turns(const magnet *m, nh_time t) {
    double seconds = t >= m->since ? (double)(t - m->since) / NH_S : -((double)(m->since - t) / NH_S);
    return m->turns + m->hertz * seconds;
}

/* A pin for the maker's tests, to be tied to ground. */
static inline void grounded(nh_part *p, int pin, const char *name) {
    if (nh_volts(p, pin) > 0.5)
        nh_fault(p, "%.1f V at %s: the maker tests with it, a circuit ties it to ground", nh_volts(p, pin), name);
}

/* The shaft of a motor or a load may carry the magnet. The stimuli come on top of it: where the magnet was
 * glued on, and what turns it on a bench without a motor. A shaft that nobody holds stands at 0. */
static inline double magnet_angle(nh_part *p, const magnet *m) {
    return magnet_turns(m, nh_now(p)) + nh_angle(p, PIN_SHAFT) / TURN;
}
static inline double magnet_speed(nh_part *p, const magnet *m) {
    return m->hertz + nh_speed(p, PIN_SHAFT) / TURN;
}

/* Nobody tells when a shaft gets faster: whoever waits for the next step of its angle looks again by then. A
 * magnet that starts with 10000 rad/s2 has gone 0.003 degrees in this time. */
#define MAGNET_LOOK (100 * NH_US)

static inline void magnet_start(nh_part *p, magnet *m) {
    *m = (magnet){nh_stimulus(p, STIM_ANGLE) / 360, nh_stimulus(p, STIM_SPEED), nh_now(p), 0x9e3779b97f4a7c15u};
}

/* A knob was turned. */
static inline void magnet_stimulus(nh_part *p, magnet *m, int index, double value) {
    m->turns = magnet_turns(m, nh_now(p));
    m->since = nh_now(p);
    if (index == STIM_ANGLE)
        m->turns = value / 360;
    if (index == STIM_SPEED)
        m->hertz = value;
}

/* A deviate with the spread of the stimulus, 1 unless somebody says otherwise, by adding up twelve even ones. */
static inline double magnet_noise(nh_part *p, magnet *m) {
    double sum = -6;
    for (int i = 0; i < 12; i++) {
        m->dice ^= m->dice << 13;
        m->dice ^= m->dice >> 7;
        m->dice ^= m->dice << 17;
        sum += (double)(m->dice >> 40) / 16777216.0;
    }
    return nh_stimulus(p, STIM_NOISE) * sum;
}

/* What the chip believes, `lag` seconds late: `limit` degrees at most for a piece whose
 * magnet sits right, `beside` more for each millimetre beside the axis. Which way the error
 * goes over a turn is an estimate: one of a circle of Hall elements repeats after half a
 * turn, that of a magnet beside the axis after a whole one. */
static inline double magnet_seen(nh_part *p, const magnet *m, double lag, double limit) {
    double real = magnet_angle(p, m) - magnet_speed(p, m) * lag;
    double error = limit * nh_stimulus(p, STIM_LINEARITY) * nh_sin(2 * TURN * real) +
                   nh_param(p, PARAM_BESIDE) * 1e3 * nh_stimulus(p, STIM_OFFSET) * nh_sin(TURN * real);
    return real + error / 360;
}

/* A fraction of a turn as a number of `bits`. */
static inline unsigned magnet_code(double turns, int bits) {
    double steps = (double)(1u << bits);
    return (unsigned)(long long)floor((turns - floor(turns)) * steps) & ((1u << bits) - 1);
}

/* An output of steps that follows the angle one step at a time, however far it jumps, so
 * that a counter behind it does not lose any. */
#define STEP_LEAST (200 * NH_NS)

typedef struct steps {
    long long at;
    nh_time next;
} steps;

/* True if it went one step on. Leaves the time of the next look in `next`. */
static inline bool steps_follow(nh_part *p, steps *s, double turns, double hertz, double per_turn, double hysteresis) {
    double at = turns * per_turn, speed = fabs(hertz * per_turn);
    long long up = (long long)floor(at), down = (long long)floor(at + hysteresis);
    bool moved = true;
    if (up > s->at)
        s->at++;
    else if (down < s->at)
        s->at--;
    else
        moved = false;
    double left = hertz >= 0 ? (double)(s->at + 1) - at : at + hysteresis - (double)s->at;
    double wait = speed > 0 ? left / speed * NH_S : 0;
    if (up > s->at || down < s->at || (speed > 0 && wait < (double)STEP_LEAST))
        s->next = nh_now(p) + STEP_LEAST;
    else
        s->next = speed > 0 && wait < 1e15 ? nh_now(p) + (nh_time)wait + 1 : NH_NEVER;
    return moved;
}

/* Two lines a quarter apart: 0 at rest at 0, `lead` rises first when the angle grows. */
static inline void steps_show(nh_part *p, const steps *s, int lead, int follow) {
    int phase = (int)(s->at & 3);
    nh_drive(p, lead, phase == 1 || phase == 2 ? NH_HIGH : NH_LOW);
    nh_drive(p, follow, phase >= 2 ? NH_HIGH : NH_LOW);
}

static inline long long steps_within(const steps *s, long long per_turn) {
    long long at = s->at % per_turn;
    return at < 0 ? at + per_turn : at;
}

static inline nh_time earlier(nh_time a, nh_time b) {
    return a < b ? a : b;
}

static inline nh_time seconds(double s) {
    return (nh_time)(s * (double)NH_S);
}

/* The absolute angle as a pulse: 4119 clocks, of which `head` are high, 4095 tell the angle
 * and 8 are low. Four chips of two makers do it alike, the AS5600 with other numbers. */
#define PWM_CLOCKS 4119
typedef struct pulse {
    nh_time next;
    double clock;  /* seconds */
    unsigned rest; /* clocks that it stays low */
    bool high;
} pulse;

/* True when the line changes: it is `high` now. */
static inline bool pulse_turns(nh_part *p, pulse *w, unsigned high_clocks, unsigned all_clocks) {
    if (nh_now(p) < w->next)
        return false;
    w->high = !w->high;
    unsigned clocks = w->high ? high_clocks : w->rest;
    if (w->high)
        w->rest = all_clocks - high_clocks;
    w->next = nh_now(p) + seconds(clocks * w->clock);
    return true;
}

#endif
