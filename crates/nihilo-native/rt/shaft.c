/* shaft.c - things that turn.
 *
 * All shaft pins on one net have the same angle. Between two changes of what the parts say, torque,
 * inertia and friction stay the same, so angle and speed have a closed form,
 *
 *     J dw/dt = T - Td sign(w) - b w,
 *
 * and are worked out when somebody asks, in as many pieces as the shaft comes to a stand or to a
 * stop on the way. Nothing is due because of a shaft, and how often it is asked changes nothing
 * but the last digits.
 *
 * A motor among the elements of a part feels its shaft and turns it. Circuit and shaft go on side by side
 * and tell each other every few dozen microseconds how it went. The torque until the next time is the
 * present one, and what the last guess missed is made good, so no momentum is lost: the speed is that of
 * the integral of the torque however it jumps in between. */
#include "core.h"

#include "nh_math.h"
#include <math.h>
#include <string.h>

static nh_shaft *shaft_at(const nh_device *d, int net) {
    return (nh_shaft *)((uint8_t *)(uintptr_t)d + nh_at.shafts) + net;
}
static nh_turner *turner_at(const nh_device *d, int pin) {
    return (nh_turner *)((uint8_t *)(uintptr_t)d + nh_at.turners) + pin;
}

/* ------------------------------------------------------------------- motion */

/* One piece: from `speed` on under a torque that does not change its direction. */
typedef struct piece {
    double speed, pull, viscous, inertia;
} piece;

/* (1 - exp(-x)) / x, and what is left of it: (x - (1 - exp(-x))) / x^2. */
static double mean_of(double x) {
    return x < 1e-3 ? 1 - x * (0.5 - x * (1.0 / 6 - x / 24)) : (1 - nh_exp(-x)) / x;
}
static double mean_of_mean(double x) {
    return x < 1e-2 ? 0.5 - x * (1.0 / 6 - x * (1.0 / 24 - x * (1.0 / 120 - x / 720))) : (1 - mean_of(x)) / x;
}

static double speed_after(const piece *p, double t) {
    double x = p->viscous * t / p->inertia;
    return p->speed + (p->pull - p->viscous * p->speed) / p->inertia * t * mean_of(x);
}
static double turned_after(const piece *p, double t) {
    double x = p->viscous * t / p->inertia;
    return p->speed * t + (p->pull - p->viscous * p->speed) / p->inertia * t * t * mean_of_mean(x);
}

/* When it stands; infinite if never. */
static double stands_after(const piece *p) {
    if (p->speed * p->pull >= 0) {
        return INFINITY;
    }
    double x = -p->viscous * p->speed / p->pull; /* > 0 */
    double ratio = x < 1e-6 ? 1 - x / 2 : nh_log(1 + x) / x;
    return -p->inertia * p->speed / p->pull * ratio;
}

/* Within a piece the speed only grows or only falls, so its ends are enough. */
static void note_speed(nh_shaft *s, double speed) {
    s->fastest = fabs(speed) > s->fastest ? fabs(speed) : s->fastest;
}

/* What the way to `angle`, where it still has `speed`, adds to the sums of friction: the energy that a piece neither
 * takes from the pull nor gives to the speed is what the viscous part has eaten. */
static void note_way(nh_shaft *s, const piece *p, double angle, double speed) {
    double way = angle - s->angle;
    s->path += fabs(way);
    if (p->viscous > 0) {
        double eaten = p->pull * way - p->inertia * (speed - p->speed) * (speed + p->speed) / 2;
        s->square += eaten > 0 ? eaten / p->viscous : 0;
    }
}

/* Moves it by at most `left` seconds, in one direction. Returns what is left. */
static double move(nh_shaft *s, double left) {
    double way = s->speed > 0 ? 1 : s->speed < 0 ? -1 : 0;
    if (way == 0) {
        bool blocked = (s->torque > 0 && s->angle >= s->highest) || (s->torque < 0 && s->angle <= s->lowest);
        if (fabs(s->torque) <= s->dry || blocked) {
            return 0;
        }
        way = s->torque > 0 ? 1 : -1;
    }
    piece p = {s->speed, s->torque - way * s->dry, s->viscous, s->inertia};
    double stand = stands_after(&p), end = stand < left ? stand : left;
    double to = s->angle + turned_after(&p, end), stop = way > 0 ? s->highest : s->lowest;
    if (way * (to - stop) > 0) {
        /* Into the stop. The angle only grows in this direction, so halving finds the moment. */
        double low = 0, high = end;
        for (int i = 0; i < 60; i++) {
            double half = (low + high) / 2;
            if (way * (s->angle + turned_after(&p, half) - stop) > 0) {
                high = half;
            } else {
                low = half;
            }
        }
        note_speed(s, speed_after(&p, high));
        note_way(s, &p, stop, speed_after(&p, high));
        s->angle = stop;
        s->speed = 0;
        return left - high;
    }
    double speed = end == stand ? 0 : speed_after(&p, end);
    note_way(s, &p, to, speed);
    s->angle = to;
    s->speed = speed;
    note_speed(s, s->speed);
    return left - end;
}

nh_shaft nh_shaft_look(const nh_device *d, int net) {
    nh_shaft s = *shaft_at(d, net);
    nh_time now = nh_time_of(d);
    double left = (double)(now - s.at) / NH_S;
    s.at = now;
    if (!(s.inertia > 0)) {
        return s;
    }
    /* A stand, a stop, a turn: each at most once while nothing else changes. */
    for (int i = 0; i < 6 && left > 0; i++) {
        left = move(&s, left);
    }
    return s;
}

/* ------------------------------------------------------------------- energy */

/* J that a part has given to its shaft s since its sums were closed. */
static double given(const nh_turner *t, const nh_shaft *s) {
    return t->torque * (s->angle - t->angle) - t->dry * (s->path - t->path) - t->viscous * (s->square - t->square);
}

/* Before the part says something else. */
static nh_turner *close_sums(nh_device *d, int pin) {
    nh_turner *t = turner_at(d, pin);
    nh_shaft s = nh_shaft_look(d, nh_pins[pin].net);
    t->work += given(t, &s);
    t->angle = s.angle;
    t->path = s.path;
    t->square = s.square;
    return t;
}

double nh_shaft_work(const nh_device *d, int part) {
    const nh_part_info *info = &nh_parts[part];
    double work = 0;
    for (int pin = info->first_pin; pin < info->first_pin + info->pins; pin++) {
        const nh_turner *t = turner_at(d, pin);
        if (nh_pins[pin].net < 0 || (t->work == 0 && t->torque == 0 && t->dry == 0 && t->viscous == 0)) {
            continue;
        }
        nh_shaft s = nh_shaft_look(d, nh_pins[pin].net);
        work += t->work + given(t, &s);
    }
    return work;
}

/* --------------------------------------------------------- what the parts say */

static void add_up(nh_device *d, int net) {
    nh_shaft s = nh_shaft_look(d, net);
    s.torque = s.rotor = s.dry = s.viscous = 0;
    s.lowest = -INFINITY;
    s.highest = INFINITY;
    for (int pin = 0; pin < nh_board.pins; pin++) {
        const nh_turner *t = turner_at(d, pin);
        if (nh_pins[pin].net != net) {
            continue;
        }
        s.torque += t->torque + t->drive;
        s.rotor += t->inertia;
        s.dry += t->dry;
        s.viscous += t->viscous;
        s.lowest = t->stops && t->lowest > s.lowest ? t->lowest : s.lowest;
        s.highest = t->stops && t->highest < s.highest ? t->highest : s.highest;
    }
    s.inertia = s.lent ? s.lent_inertia : s.rotor;
    s.torque += s.lent ? s.lent_torque : 0;
    /* A stop that is put where the shaft has been turns it back. */
    if (s.angle > s.highest || s.angle < s.lowest) {
        s.angle = s.angle > s.highest ? s.highest : s.lowest;
        s.speed = 0;
    }
    *shaft_at(d, net) = s;
}

/* How often motors and shafts tell each other. Currents take longer than that to change, L / R of the
 * smallest motors is 0.1 ms, and speeds take much longer. */
#define SPIN_FAST (50 * NH_US)
#define SPIN_EXACT (20 * NH_US)
void nh_shaft_lend(nh_device *d, int net, const nh_lent *lent) {
    nh_shaft *s = shaft_at(d, net);
    s->fastest = nh_shaft_look(d, net).fastest;
    note_speed(s, lent->speed);
    s->at = nh_time_of(d);
    s->angle = lent->angle;
    s->speed = lent->speed;
    s->lent = true;
    s->lent_inertia = lent->inertia;
    s->lent_torque = lent->torque;
    s->load_inertia = lent->load_inertia;
    s->load = lent->load;
    add_up(d, net);
}

void nh_shaft_start(nh_device *d) {
    for (int net = 0; net < nh_board.nets; net++) {
        *shaft_at(d, net) = (nh_shaft){.lowest = -INFINITY, .highest = INFINITY};
    }
    /* Not at 0, when parts have not said yet what they weigh. */
    d->due[NH_SPIN] = nh_board.motors ? SPIN_EXACT : NH_NEVER;
    nh_others_next(d);
}

void nh_shaft_reset_stats(nh_device *d) {
    for (int net = 0; net < nh_board.nets; net++) {
        nh_shaft *s = shaft_at(d, net);
        *s = nh_shaft_look(d, net);
        s->fastest = fabs(s->speed);
    }
    for (int pin = 0; pin < nh_board.pins; pin++) {
        if (nh_pins[pin].net >= 0) {
            close_sums(d, pin)->work = 0;
        }
    }
}

void nh_shaft_power(nh_device *d, int part) {
    const nh_part_info *info = &nh_parts[part];
    bool changed = false;
    for (int pin = info->first_pin; pin < info->first_pin + info->pins; pin++) {
        nh_turner *t = turner_at(d, pin);
        /* Magnets need no supply. */
        nh_turner left;
        memset(&left, 0, sizeof left);
        left.drive = t->drive;
        left.seen = t->seen;
        left.work = t->work;
        left.angle = t->angle;
        left.path = t->path;
        left.square = t->square;
        if (memcmp(t, &left, sizeof left) != 0) {
            bool weighed = t->inertia != 0;
            close_sums(d, pin);
            left.work = t->work;
            left.angle = t->angle;
            left.path = t->path;
            left.square = t->square;
            memcpy(t, &left, sizeof left);
            int net = nh_pins[pin].net;
            if (net >= 0) {
                add_up(d, net);
                if (weighed && shaft_at(d, net)->lent) {
                    changed = true;
                }
            }
        }
    }
    if (changed && nh_moves) {
        nh_moves->rotor(d);
    }
}

/* ------------------------------------------------------------------- motors */

void nh_shaft_due(nh_device *d) {
    nh_circuit *c = nh_circuit_at(d);
    nh_time last = d->now, every = d->exact ? SPIN_EXACT : SPIN_FAST;
    double seconds = (double)every / NH_S;
    /* All torques first: motors may share a shaft. */
    for (int i = 0; i < nh_board.motors; i++) {
        const nh_motor_info *m = &nh_motors[i];
        nh_turner *t = turner_at(d, m->pin);
        double impulse = nh_circuit_impulse(c, last, m->param), torque = nh_circuit_torque(c, last, m->param);
        t->drive = torque + impulse / seconds - t->seen;
        t->seen = torque;
    }
    for (int i = 0; i < nh_board.motors; i++) {
        const nh_motor_info *m = &nh_motors[i];
        int net = nh_pins[m->pin].net;
        add_up(d, net);
        const nh_shaft *s = shaft_at(d, net);
        if (!(s->inertia > 0)) {
            nh_die("`%s`: its motor is on a shaft on which nothing has a moment of inertia",
                   nh_parts[nh_pins[m->pin].part].path);
        }
        nh_shaft then = *s;
        double left = seconds;
        for (int k = 0; k < 6 && left > 0; k++) {
            left = move(&then, left);
        }
        nh_circuit_turn(c, last, m->param, s->angle, s->speed, (then.speed - s->speed) / seconds);
    }
    nh_disturbed(d);
    d->due[NH_SPIN] = last + every;
    nh_others_next(d);
}

/* ------------------------------------------------------------------ services */

static int pin_of(const nh_part *p, const char *service, int pin) {
    const nh_part_info *info = &nh_parts[p->index];
    if (pin < 0 || pin >= info->pins) {
        nh_die("`%s`: %s() for number %d of %d", info->path, service, pin, info->pins);
    }
    return info->first_pin + pin;
}

static void check(const nh_part *p, const char *service, double a, double b) {
    if (!isfinite(a) || !isfinite(b)) {
        nh_die("`%s`: %s() with a value that is not a number", nh_parts[p->index].path, service);
    }
}

static const nh_device *seen_by(const nh_part *p) {
    return (const nh_device *)((const uint8_t *)(p - p->index) - nh_at.parts);
}

double nh_angle(nh_part *p, int pin) {
    return nh_shaft_look(seen_by(p), nh_pins[pin_of(p, "nh_angle", pin)].net).angle;
}

double nh_speed(nh_part *p, int pin) {
    return nh_shaft_look(seen_by(p), nh_pins[pin_of(p, "nh_speed", pin)].net).speed;
}

nh_shaft_load nh_on_shaft(nh_part *p, int pin) {
    const nh_device *d = seen_by(p);
    int n = pin_of(p, "nh_on_shaft", pin);
    nh_shaft_load all = {0, 0};
    for (int i = 0; i < nh_board.pins; i++) {
        if (i != n && nh_pins[i].net == nh_pins[n].net) {
            all.torque += turner_at(d, i)->torque + turner_at(d, i)->drive;
            all.inertia += turner_at(d, i)->inertia;
        }
    }
    const nh_shaft *s = shaft_at(d, nh_pins[n].net);
    if (s->lent) {
        /* The bodies count the inertia of all parts, this one's too. */
        all.torque += s->load;
        all.inertia = s->load_inertia - turner_at(d, n)->inertia;
    }
    return all;
}

void nh_torque(nh_part *p, int pin, double newton_metres) {
    nh_device *d = nh_acting(p, "nh_torque");
    int n = pin_of(p, "nh_torque", pin);
    check(p, "nh_torque", newton_metres, 0);
    nh_turner *t = turner_at(d, n);
    if (!p->on || t->torque == newton_metres) {
        return;
    }
    close_sums(d, n)->torque = newton_metres;
    add_up(d, nh_pins[n].net);
    if (!(shaft_at(d, nh_pins[n].net)->inertia > 0)) {
        nh_die("`%s`: nh_torque() on a shaft on which nothing has a moment of inertia", nh_parts[p->index].path);
    }
}

void nh_inertia(nh_part *p, int pin, double kgm2) {
    nh_device *d = nh_acting(p, "nh_inertia");
    int n = pin_of(p, "nh_inertia", pin);
    check(p, "nh_inertia", kgm2, 0);
    if (p->on) {
        nh_turner *t = turner_at(d, n);
        if (t->inertia == kgm2) {
            return;
        }
        t->inertia = kgm2;
        int net = nh_pins[n].net;
        if (net >= 0) {
            add_up(d, net);
            if (shaft_at(d, net)->lent && nh_moves) {
                nh_moves->rotor(d);
            }
        }
    }
}

void nh_friction(nh_part *p, int pin, double dry, double viscous) {
    nh_device *d = nh_acting(p, "nh_friction");
    int n = pin_of(p, "nh_friction", pin);
    check(p, "nh_friction", dry, viscous);
    if (dry < 0 || viscous < 0) {
        nh_die("`%s`: nh_friction() that drives", nh_parts[p->index].path);
    }
    if (p->on) {
        close_sums(d, n)->dry = dry;
        turner_at(d, n)->viscous = viscous;
        add_up(d, nh_pins[n].net);
    }
}

void nh_stops(nh_part *p, int pin, double lowest, double highest) {
    nh_device *d = nh_acting(p, "nh_stops");
    int n = pin_of(p, "nh_stops", pin);
    if (!(lowest <= highest)) {
        nh_die("`%s`: nh_stops() from %g to %g", nh_parts[p->index].path, lowest, highest);
    }
    if (p->on) {
        turner_at(d, n)->stops = true;
        turner_at(d, n)->lowest = lowest;
        turner_at(d, n)->highest = highest;
        add_up(d, nh_pins[n].net);
    }
}
