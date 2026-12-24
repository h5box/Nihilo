/* shaft.c - things that turn.
 *
 * All shaft pins on one net have the same angle. Between two changes of what the parts say, torque,
 * inertia and friction stay the same, so angle and speed have a closed form,
 *
 *     J dw/dt = T - Td sign(w) - b w,
 *
 * and are worked out when somebody asks, in as many pieces as the shaft comes to a stand or to a
 * stop on the way. Nothing is due because of a shaft, and how often it is asked changes nothing
 * but the last digits. */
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
        s->angle = stop;
        s->speed = 0;
        return left - high;
    }
    s->angle = to;
    s->speed = end == stand ? 0 : speed_after(&p, end);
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
        s.torque += t->torque;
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

void nh_shaft_lend(nh_device *d, int net, double angle, double speed, double inertia, double torque) {
    nh_shaft *s = shaft_at(d, net);
    s->at = nh_time_of(d);
    s->angle = angle;
    s->speed = speed;
    s->lent = true;
    s->lent_inertia = inertia;
    s->lent_torque = torque;
    add_up(d, net);
}

void nh_shaft_start(nh_device *d) {
    for (int net = 0; net < nh_board.nets; net++) {
        *shaft_at(d, net) = (nh_shaft){.lowest = -INFINITY, .highest = INFINITY};
    }
}

void nh_shaft_power(nh_device *d, int part) {
    const nh_part_info *info = &nh_parts[part];
    static const nh_turner nothing;
    for (int pin = info->first_pin; pin < info->first_pin + info->pins; pin++) {
        nh_turner *t = turner_at(d, pin);
        if (memcmp(t, &nothing, sizeof nothing) != 0) {
            memset(t, 0, sizeof *t);
            add_up(d, nh_pins[pin].net);
        }
    }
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

void nh_torque(nh_part *p, int pin, double newton_metres) {
    nh_device *d = nh_acting(p, "nh_torque");
    int n = pin_of(p, "nh_torque", pin);
    check(p, "nh_torque", newton_metres, 0);
    nh_turner *t = turner_at(d, n);
    if (!p->on || t->torque == newton_metres) {
        return;
    }
    t->torque = newton_metres;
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
        turner_at(d, n)->inertia = kgm2;
        add_up(d, nh_pins[n].net);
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
        turner_at(d, n)->dry = dry;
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
