/* circuit.c - a stand-in for the circuit, for tests of everything around it.
 *
 * Wires are ideal: a node has exactly the voltage of its strongest driver, that
 * is the source with the least resistance on the way through resistors and closed
 * switches. Whatever changes a driver shows DELAY later. Without any driver a node
 * keeps its voltage. Voltages are straight lines between two changes, so that
 * crossings, extremes and integrals are exact. Capacitors do nothing; a discharge
 * falls in a straight line to nothing within ohms * farads.
 *
 * A supply of more than 1000 V is a circuit without a solution. */
#include "fake.h"

#include "nh_math.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

#define DELAY NH_NS
#define QUEUE 256
#define FAR 1e8 /* ohms that do not connect */

typedef struct line {
    double from, to;
    nh_time start, end;
} line;

typedef enum { DRIVE, PULL, PARAM, INJECT } change_kind;

/* Something that shows at `at`. */
typedef struct change {
    nh_time at;
    int32_t kind, index;
    double value;
    nh_time end;
} change;

typedef struct node {
    line volts;
    int32_t follows; /* parameter whose line it is, or -1 */
    int32_t pad;
    double ohms;
} node;

/* `until`: everything before is counted. */
typedef struct meter {
    nh_time until;
    double min, max, volt_seconds, rises, falls, before;
} meter;

typedef struct part_meter {
    nh_time until;
    double amps, coulombs, peak_amps, peak_volts, joules, peak_watts;
    double total; /* coulombs since the start */
} part_meter;

typedef struct window {
    double min, max;
    int32_t net; /* -1: closed */
    int32_t pad;
} window;

struct nh_circuit {
    nh_time now;
    uint32_t first, count; /* of the queue */
    int32_t fresh, events, event, wrong;
    line ambient;
    change queue[QUEUE];
    window windows[NH_WINDOWS];
    /* Behind it the arrays of places(), one entry per parameter, node, net, pin
     * or part. */
};

/* ------------------------------------------------------------------ memory */

typedef struct shape {
    size_t size, outside, shown; /* a line per parameter: given, and with DELAY */
    size_t nodes, meters, parts, loads, over;
    size_t sparks, next_sparks; /* injections, the present ones since .. */
    size_t since;
    size_t told, out, pull, level; /* pins; `told` is what `out` and `pull` become */
    size_t traced, tuned, on, list;
} shape;

static size_t piece(size_t *end, int count, size_t size) {
    size_t start = (*end + 15) & ~(size_t)15;
    *end = start + (size_t)count * size;
    return start;
}

static const shape *places(void) {
    static shape s;
    if (!s.size) {
        size_t end = sizeof(nh_circuit);
        s.outside = piece(&end, fake_param_count, sizeof(line));
        s.shown = piece(&end, fake_param_count, sizeof(line));
        s.nodes = piece(&end, fake_node_count, sizeof(node));
        s.meters = piece(&end, fake_net_count, sizeof(meter));
        s.parts = piece(&end, fake_part_count, sizeof(part_meter));
        s.loads = piece(&end, fake_pin_count, sizeof(double));
        s.sparks = piece(&end, fake_net_count, sizeof(nh_injection));
        s.next_sparks = piece(&end, fake_net_count, sizeof(nh_injection));
        s.since = piece(&end, fake_net_count, sizeof(nh_time));
        s.over = piece(&end, fake_pin_count, sizeof(double));
        s.told = piece(&end, fake_pin_count, 1);
        s.out = piece(&end, fake_pin_count, 1);
        s.pull = piece(&end, fake_pin_count, 1);
        s.level = piece(&end, fake_pin_count, 1);
        s.traced = piece(&end, fake_net_count, 1);
        s.tuned = piece(&end, fake_param_count, 1);
        s.on = piece(&end, fake_part_count, 1);
        s.list = piece(&end, fake_part_count + fake_pin_count + 1, sizeof(int32_t));
        s.size = piece(&end, 0, 0);
    }
    return &s;
}

#define PLACE(name, type)                                                                                              \
    static type *name##_of(const nh_circuit *c) {                                                                      \
        return (type *)(void *)((uint8_t *)(uintptr_t)c + places()->name);                                             \
    }
PLACE(outside, line)
PLACE(shown, line)
PLACE(nodes, node)
PLACE(meters, meter)
PLACE(parts, part_meter)
PLACE(loads, double)
PLACE(sparks, nh_injection)
PLACE(next_sparks, nh_injection)
PLACE(since, nh_time)
PLACE(over, double)
PLACE(told, uint8_t)
PLACE(out, uint8_t)
PLACE(pull, uint8_t)
PLACE(level, uint8_t)
PLACE(traced, uint8_t)
PLACE(tuned, uint8_t)
PLACE(on, uint8_t)
PLACE(list, int32_t)

size_t nh_circuit_size(void) {
    return places()->size;
}

/* ------------------------------------------------------------------- lines */

static double at(const line *l, nh_time t) {
    if (t >= l->end) {
        return l->to;
    }
    return l->from + (l->to - l->from) * ((double)(t - l->start) / (double)(l->end - l->start));
}

static void turn(line *l, nh_time t, double to, nh_time end) {
    l->from = at(l, t);
    l->to = to;
    l->start = t;
    l->end = end > t ? end : t;
}

static double volts_at(const nh_circuit *c, int n, nh_time t) {
    const node *x = nodes_of(c) + n;
    return at(x->follows >= 0 ? shown_of(c) + x->follows : &x->volts, t);
}

static nh_time sooner(nh_time a, nh_time b) {
    return a < b ? a : b;
}

/* ----------------------------------------------------------------- drivers */

static bool offer(node *n, double ohms, int follows, const line *volts) {
    if (ohms >= n->ohms || ohms >= FAR) {
        return false;
    }
    n->ohms = ohms;
    n->follows = follows;
    if (follows < 0) {
        n->volts = *volts;
    }
    return true;
}

static line steady(double volts) {
    return (line){volts, volts, 0, 0};
}

static void offer_steady(node *n, double ohms, double volts) {
    line l = steady(volts);
    offer(n, ohms, -1, &l);
}

/* A pin that is high or pulls up passes on what its supply had before. */
static void offer_supply(const nh_circuit *c, node *all, const node *before, const fake_pin *p, double ohms) {
    if (p->supply < 0) {
        offer_steady(all + p->net, ohms, p->ideal);
    } else {
        const node *s = before + p->supply;
        line l = steady(at(&s->volts, c->now));
        offer(all + p->net, ohms, s->follows, s->follows < 0 ? &l : NULL);
    }
}

static void offer_pins(const nh_circuit *c, node *all, const node *before) {
    for (int i = 0; i < fake_pin_count; i++) {
        const fake_pin *p = &fake_pins[i];
        uint8_t out = out_of(c)[i], pull = pull_of(c)[i];
        if (out == NH_LOW && p->drive_ohms > 0) {
            offer_steady(all + p->net, p->drive_ohms, 0);
        } else if (out == NH_HIGH && p->drive_ohms > 0) {
            offer_supply(c, all, before, p, p->drive_ohms);
        }
        if (pull == NH_LOW && p->pull_ohms > 0) {
            offer_steady(all + p->net, p->pull_ohms, 0);
        } else if (pull == NH_HIGH && p->pull_ohms > 0) {
            offer_supply(c, all, before, p, p->pull_ohms);
        }
    }
}

/* From now to the end of this 64th of a period. */
static line chord(const nh_injection *s, nh_time now) {
    double step = 1e12 / s->hertz / 64, w = 6.283185307179586e-12 * s->hertz;
    nh_time end = (nh_time)(ceil((floor((double)now / step) + 1) * step)) + 1;
    return (line){s->volts + s->amplitude * nh_sin(w * (double)now), s->volts + s->amplitude * nh_sin(w * (double)end),
                  now, end};
}

static void offer_injections(const nh_circuit *c, node *all) {
    for (int i = 0; i < fake_net_count; i++) {
        const nh_injection *s = sparks_of(c) + i;
        line l = s->kind == NH_INJ_SINE ? chord(s, c->now) : steady(s->volts);
        if (s->kind == NH_INJ_DISCHARGE) {
            nh_time start = since_of(c)[i], end = start + (nh_time)(s->ohms * s->farads * 1e12 + 0.5);
            l = (line){s->volts, 0, start, end};
            if (end <= c->now) {
                continue;
            }
        }
        if (s->kind != NH_INJ_NONE) {
            offer(all + i, s->ohms, -1, &l);
        }
    }
}

static double value_of(const nh_circuit *c, int param) {
    return at(shown_of(c) + param, c->now);
}

static bool spread(const nh_circuit *c, node *all) {
    bool changed = false;
    for (int i = 0; i < fake_element_count; i++) {
        const fake_element *e = &fake_elements[i];
        if (e->kind == FAKE_SUPPLY) {
            continue;
        }
        double ohms = value_of(c, e->param);
        if (e->kind == FAKE_SWITCH && value_of(c, e->param + 2) < 0.5) {
            continue;
        }
        node *a = all + e->a, *b = all + e->b;
        changed |= offer(b, a->ohms + ohms, a->follows, &a->volts);
        changed |= offer(a, b->ohms + ohms, b->follows, &b->volts);
    }
    return changed;
}

/* Finds the strongest driver of every node. A supply that is itself driven by a
 * pin takes another round. */
static void resolve(nh_circuit *c) {
    node *all = nodes_of(c), before[fake_node_count];
    for (int i = 0; i < fake_node_count; i++) {
        if (all[i].follows >= 0) {
            all[i].volts = steady(volts_at(c, i, c->now));
        } else {
            all[i].volts = all[i].volts.end > c->now ? all[i].volts : steady(all[i].volts.to);
        }
        before[i] = all[i];
    }
    for (int round = 0; round < 4; round++) {
        node last[fake_node_count];
        memcpy(last, round ? all : before, sizeof last);
        for (int i = 0; i < fake_node_count; i++) {
            all[i].ohms = INFINITY;
            all[i].follows = -1;
            all[i].volts = steady(at(&before[i].volts, c->now));
        }
        offer_steady(all + fake_ground, 0, 0);
        for (int i = 0; i < fake_element_count; i++) {
            const fake_element *e = &fake_elements[i];
            if (e->kind == FAKE_SUPPLY) {
                offer(all + e->a, value_of(c, e->param + 1), e->param, NULL);
            }
        }
        offer_injections(c, all);
        offer_pins(c, all, last);
        while (spread(c, all)) {
        }
    }
    for (int i = 0; i < fake_node_count; i++) {
        all[i].ohms = 0;
    }
}

/* --------------------------------------------------------------- crossings */

static double threshold(const nh_circuit *c, int pin, bool high, nh_time t) {
    const fake_pin *p = &fake_pins[pin];
    double supply = p->supply < 0 ? p->ideal : volts_at(c, p->supply, t);
    return high ? p->vih_ratio * supply + p->vih_offset : p->vil_ratio * supply + p->vil_offset;
}

/* Whether the input reads the other level at t than it does now. */
static bool pin_turns(const nh_circuit *c, int pin, nh_time t) {
    double v = volts_at(c, fake_pins[pin].net, t);
    return level_of(c)[pin] ? v < threshold(c, pin, false, t) : v > threshold(c, pin, true, t);
}

static bool part_turns(const nh_circuit *c, int part, nh_time t) {
    const fake_part *p = &fake_parts[part];
    double v = p->supply < 0 ? 0 : volts_at(c, p->supply, t);
    return p->supply < 0 ? false : on_of(c)[part] ? v < p->off : v > p->on;
}

/* First moment after now, no later than `end`, at which a line has crossed. */
static nh_time crossing(const nh_circuit *c, bool (*turns)(const nh_circuit *, int, nh_time), int index, nh_time end) {
    nh_time low = c->now, high = end;
    if (!turns(c, index, end)) {
        return NH_NEVER;
    }
    while (high - low > 1) {
        nh_time middle = low + (high - low) / 2;
        if (turns(c, index, middle)) {
            high = middle;
        } else {
            low = middle;
        }
    }
    return high;
}

/* ------------------------------------------------------------------ meters */

/* Voltages have been straight lines and loads constant since the last count. */
static void measure_part(const nh_circuit *c, int part, nh_time t) {
    part_meter *m = parts_of(c) + part;
    int supply = fake_parts[part].supply;
    double v = supply < 0 ? 0 : 0.5 * (volts_at(c, supply, m->until) + volts_at(c, supply, t));
    double seconds = (double)(t - m->until) * 1e-12;
    m->until = t;
    m->coulombs += m->amps * seconds;
    m->total += m->amps * seconds;
    m->joules += m->amps * v * seconds;
    m->peak_volts = fmax(m->peak_volts, v);
    m->peak_amps = fmax(m->peak_amps, m->amps);
    m->peak_watts = fmax(m->peak_watts, m->amps * v);
}

static void measure(const nh_circuit *c, nh_time t) {
    for (int i = 0; i < fake_part_count; i++) {
        measure_part(c, i, t);
    }
    for (int i = 0; i < fake_pin_count; i++) {
        const fake_pin *p = &fake_pins[i];
        if (p->supply >= 0) {
            over_of(c)[i] = fmax(over_of(c)[i], volts_at(c, p->net, t) - volts_at(c, p->supply, t));
        }
    }
    for (int i = 0; i < fake_net_count; i++) {
        meter *m = meters_of(c) + i;
        double before = volts_at(c, i, m->until), v = volts_at(c, i, t);
        m->volt_seconds += 0.5 * (before + v) * (double)(t - m->until) * 1e-12;
        m->min = fmin(m->min, v);
        m->max = fmax(m->max, v);
        m->until = t;
    }
}

static void widen(nh_circuit *c, nh_time t) {
    for (int i = 0; i < NH_WINDOWS; i++) {
        window *w = &c->windows[i];
        if (w->net >= 0) {
            double v = volts_at(c, w->net, t);
            w->min = fmin(w->min, v);
            w->max = fmax(w->max, v);
        }
    }
}

static bool moves(const nh_circuit *c, int n) {
    const node *x = nodes_of(c) + n;
    const line *l = x->follows >= 0 ? shown_of(c) + x->follows : &x->volts;
    return l->end > c->now && l->from != l->to;
}

/* Corners and steps of the curves; `before` are the voltages until now. */
static void draw(nh_circuit *c, const double *before, const bool *moved) {
    for (int i = 0; i < fake_net_count; i++) {
        double v = volts_at(c, i, c->now);
        if (traced_of(c)[i] && (v != before[i] || moved[i] || moves(c, i))) {
            nh_trace(c, i, c->now, before[i]);
            nh_trace(c, i, c->now, v);
        }
    }
}

/* -------------------------------------------------------------------- time */

static void later(nh_circuit *c, nh_time t, change_kind kind, int index, double value, nh_time end) {
    if (c->count == QUEUE) {
        c->wrong = 2;
        return;
    }
    change *x = &c->queue[(c->first + c->count++) % QUEUE];
    x->at = t + DELAY;
    x->kind = kind;
    x->index = index;
    x->value = value;
    x->end = end > t ? end + DELAY : t + DELAY;
}

void nh_circuit_start(nh_circuit *c, nh_fidelity f, const double *param, double ambient_c) {
    (void)f;
    memset(c, 0, nh_circuit_size());
    c->ambient = steady(ambient_c);
    c->fresh = true;
    for (int i = 0; i < fake_param_count; i++) {
        outside_of(c)[i] = shown_of(c)[i] = steady(param[i]);
    }
    for (int i = 0; i < fake_node_count; i++) {
        nodes_of(c)[i].follows = -1;
    }
    for (int i = 0; i < NH_WINDOWS; i++) {
        c->windows[i].net = -1;
    }
    if (fake_param_count) {
        later(c, 0, PARAM, 0, param[0], 0);
    }
}

/* Where the straight lines end. */
static nh_time next_corner(const nh_circuit *c) {
    nh_time t = c->count ? c->queue[c->first].at : NH_NEVER;
    for (int i = 0; i < fake_param_count; i++) {
        const line *l = shown_of(c) + i;
        t = l->end > c->now ? sooner(t, l->end) : t;
    }
    for (int i = 0; i < fake_node_count; i++) {
        const node *n = nodes_of(c) + i;
        t = n->follows < 0 && n->volts.end > c->now ? sooner(t, n->volts.end) : t;
    }
    return t;
}

static bool anything_moves(const nh_circuit *c) {
    bool any = false;
    for (int i = 0; i < fake_node_count; i++) {
        any |= moves(c, i);
    }
    return any;
}

/* A stimulus closes a switch half way. */
static bool switch_turns(const nh_circuit *c, int element, nh_time t) {
    const fake_element *e = &fake_elements[element];
    const line *closed = shown_of(c) + e->param + 2;
    return e->kind == FAKE_SWITCH && (at(closed, t) < 0.5) != (at(closed, c->now) < 0.5);
}

nh_time nh_circuit_next(nh_circuit *c) {
    if (c->fresh) {
        return 0;
    }
    nh_time t = next_corner(c);
    if (t == NH_NEVER) {
        return t;
    }
    for (int i = 0; i < fake_element_count; i++) {
        t = sooner(t, crossing(c, switch_turns, i, t));
    }
    if (!anything_moves(c)) {
        return t;
    }
    for (int i = 0; i < fake_part_count; i++) {
        t = sooner(t, crossing(c, part_turns, i, t));
    }
    for (int i = 0; i < fake_pin_count; i++) {
        if (fake_pins[i].input && on_of(c)[fake_pins[i].part]) {
            t = sooner(t, crossing(c, pin_turns, i, t));
        }
    }
    return t;
}

static void apply(nh_circuit *c, const change *x) {
    switch ((change_kind)x->kind) {
    case DRIVE:
        out_of(c)[x->index] = (uint8_t)x->value;
        break;
    case PULL:
        pull_of(c)[x->index] = (uint8_t)x->value;
        break;
    case PARAM:
        turn(shown_of(c) + x->index, x->at, x->value, x->end);
        break;
    case INJECT:
        sparks_of(c)[x->index] = next_sparks_of(c)[x->index];
        since_of(c)[x->index] = x->at;
        break;
    }
}

/* Events are kept as part * 2 + on, or -1 - (pin * 2 + high). */
static void note(nh_circuit *c, int32_t event) {
    list_of(c)[c->events++] = event;
}

static void note_edge(nh_circuit *c, int pin, bool high, bool counts) {
    level_of(c)[pin] = high;
    note(c, -1 - (pin * 2 + high));
    const fake_pin *p = &fake_pins[pin];
    int first = 0;
    while (!fake_pins[first].input || fake_pins[first].net != p->net) {
        first++;
    }
    if (first == pin && counts) {
        meters_of(c)[p->net].rises += high;
        meters_of(c)[p->net].falls += !high;
    }
}

static void part_goes_off(nh_circuit *c, int part) {
    const fake_part *p = &fake_parts[part];
    on_of(c)[part] = false;
    note(c, part * 2);
    parts_of(c)[part].amps = 0;
    for (int i = p->first_pin; i < p->first_pin + p->pins; i++) {
        level_of(c)[i] = false;
        loads_of(c)[i] = 0;
        if (told_of(c)[i] & 3) {
            later(c, c->now, DRIVE, i, NH_Z, 0);
        }
        if (told_of(c)[i] >> 2) {
            later(c, c->now, PULL, i, NH_Z, 0);
        }
        told_of(c)[i] = 0;
    }
    for (int i = p->first_param; i < p->first_param + p->params; i++) {
        if (tuned_of(c)[i]) {
            const line *l = outside_of(c) + i;
            tuned_of(c)[i] = false;
            later(c, c->now, PARAM, i, at(l, c->now), 0);
            later(c, c->now, PARAM, i, l->to, l->end);
        }
    }
}

static void part_comes_on(nh_circuit *c, int part) {
    const fake_part *p = &fake_parts[part];
    on_of(c)[part] = true;
    note(c, part * 2 + 1);
    for (int i = p->first_pin; i < p->first_pin + p->pins; i++) {
        if (fake_pins[i].input && pin_turns(c, i, c->now)) {
            note_edge(c, i, true, false);
        }
    }
}

/* Goes on to t; true when a driver is another one then. */
static bool go_on(nh_circuit *c, nh_time t) {
    bool changed = false;
    for (int i = 0; i < fake_element_count; i++) {
        changed |= switch_turns(c, i, t);
    }
    for (int i = 0; i < fake_node_count; i++) {
        const node *n = nodes_of(c) + i;
        changed |= n->follows < 0 && n->volts.start != n->volts.end && n->volts.end == t;
    }
    c->now = t;
    while (c->count && c->queue[c->first].at == t) {
        apply(c, &c->queue[c->first]);
        c->first = (c->first + 1) % QUEUE;
        c->count--;
        changed = true;
    }
    return changed;
}

static void find_events(nh_circuit *c, bool fresh) {
    c->events = c->event = 0;
    for (int i = 0; i < fake_part_count; i++) {
        if (on_of(c)[i] && part_turns(c, i, c->now)) {
            part_goes_off(c, i);
        }
    }
    for (int i = 0; i < fake_part_count; i++) {
        if (!on_of(c)[i] && fake_parts[i].modelled && (fake_parts[i].supply < 0 ? fresh : part_turns(c, i, c->now))) {
            part_comes_on(c, i);
        }
    }
    for (int i = 0; i < fake_pin_count; i++) {
        if (fake_pins[i].input && on_of(c)[fake_pins[i].part] && pin_turns(c, i, c->now)) {
            note_edge(c, i, !level_of(c)[i], true);
        }
    }
}

void nh_circuit_advance(nh_circuit *c, nh_time t) {
    double before[fake_net_count + 1];
    bool moved[fake_net_count + 1], fresh = c->fresh;
    measure(c, t);
    widen(c, t);
    for (int i = 0; i < fake_net_count; i++) {
        before[i] = volts_at(c, i, t);
        moved[i] = moves(c, i);
    }
    c->fresh = false;
    if (go_on(c, t)) {
        resolve(c);
        measure(c, t);
        widen(c, t);
    }
    draw(c, before, moved);
    find_events(c, fresh);
    for (int i = 0; i < fake_element_count; i++) {
        if (fake_elements[i].kind == FAKE_SUPPLY && value_of(c, fake_elements[i].param) > 1000) {
            c->wrong = 1 + fake_elements[i].a * 4;
        }
    }
}

bool nh_circuit_event(nh_circuit *c, nh_event *e) {
    if (c->event == c->events) {
        return false;
    }
    int32_t x = list_of(c)[c->event++];
    e->kind = x < 0 ? NH_EV_EDGE : NH_EV_POWER;
    x = x < 0 ? -1 - x : x;
    e->index = x / 2;
    e->high = x % 2;
    return true;
}

/* ----------------------------------------------------------------- changes */

/* It keeps no copy of anything that somebody could have changed behind its back. */
void nh_circuit_changed(void) {}

void nh_circuit_drive(nh_circuit *c, nh_time t, int pin, nh_out out) {
    told_of(c)[pin] = (uint8_t)((told_of(c)[pin] & ~3) | out);
    later(c, t, DRIVE, pin, out, 0);
}

void nh_circuit_pull(nh_circuit *c, nh_time t, int pin, nh_out pull) {
    told_of(c)[pin] = (uint8_t)((told_of(c)[pin] & 3) | pull << 2);
    later(c, t, PULL, pin, pull, 0);
}

void nh_circuit_load(nh_circuit *c, nh_time t, int pin, double amps) {
    measure_part(c, fake_pins[pin].part, t);
    parts_of(c)[fake_pins[pin].part].amps += amps - loads_of(c)[pin];
    loads_of(c)[pin] = amps;
}

void nh_circuit_param(nh_circuit *c, nh_time t, int param, double value, nh_time end, bool tuned) {
    if (tuned) {
        tuned_of(c)[param] = true;
        later(c, t, PARAM, param, value, 0);
        return;
    }
    turn(outside_of(c) + param, t, value, end);
    if (!tuned_of(c)[param]) {
        later(c, t, PARAM, param, value, end);
    }
}

void nh_circuit_lean(nh_circuit *c, nh_time t, int param, double by) {
    const line *l = outside_of(c) + param;
    tuned_of(c)[param] = by != 0;
    later(c, t, PARAM, param, at(l, t) + by, 0);
    if (by == 0) {
        later(c, t, PARAM, param, l->to, l->end);
    }
}

double nh_circuit_given(const nh_circuit *c, nh_time t, int param) {
    return at(outside_of(c) + param, t);
}

void nh_circuit_ambient(nh_circuit *c, nh_time t, double celsius, nh_time end) {
    turn(&c->ambient, t, celsius, end);
}

void nh_circuit_inject(nh_circuit *c, nh_time t, int net, const nh_injection *what) {
    next_sparks_of(c)[net] = *what;
    later(c, t, INJECT, net, 0, 0);
}

/* --------------------------------------------------------------- questions */

bool nh_circuit_level(const nh_circuit *c, int pin) {
    return level_of(c)[pin];
}

double nh_circuit_volts(const nh_circuit *c, nh_time t, int net) {
    return volts_at(c, net, t);
}

double nh_circuit_volt_seconds(nh_circuit *c, nh_time t, int pin) {
    int net = fake_pins[pin].net;
    if (net < 0)
        return 0;
    measure(c, t);
    return meters_of(c)[net].before + meters_of(c)[net].volt_seconds;
}

bool nh_circuit_is_small(void) {
    return false;
}
void nh_circuit_look_at(nh_circuit *c, int net) {
    (void)c, (void)net;
}
bool nh_circuit_eye(nh_circuit *c, nh_time t, int pin, double volts) {
    (void)c, (void)t, (void)pin, (void)volts;
    return false;
}
double nh_circuit_read(nh_circuit *c, nh_time t, int pin) {
    return volts_at(c, fake_pins[pin].net, t);
}

/* No pair of transistors goes by its mean here: all of them follow their gates. */
bool nh_circuit_half(nh_circuit *c, nh_time t, int high, int low, const nh_half *how) {
    (void)c, (void)t, (void)high, (void)low, (void)how;
    return false;
}

bool nh_circuit_half_now(const nh_circuit *c, nh_time t, int high, nh_half_now *now) {
    (void)c, (void)t, (void)high, (void)now;
    return false;
}

bool nh_circuit_within(nh_circuit *c, nh_time t, int count, const nh_within *range) {
    (void)c, (void)t, (void)range;
    return count == 0;
}

nh_left nh_circuit_left(const nh_circuit *c, nh_time t) {
    (void)c, (void)t;
    return (nh_left){0};
}

double nh_circuit_taken(const nh_circuit *c, nh_time t, int net) {
    (void)c, (void)t, (void)net;
    return NAN;
}

void nh_circuit_every_pulse(nh_circuit *c, nh_time t) {
    (void)c, (void)t;
}

double nh_circuit_ambient_now(const nh_circuit *c, nh_time t) {
    return at(&c->ambient, t);
}

/* No battery is in it. */
double nh_circuit_charge(const nh_circuit *c, nh_time t, int param) {
    (void)c, (void)t, (void)param;
    return 0;
}

double nh_circuit_param_now(const nh_circuit *c, nh_time t, int param) {
    return at(shown_of(c) + param, t);
}

/* There are no motors in this circuit. */
void nh_circuit_turn(nh_circuit *c, nh_time t, int param, double angle, double speed, double acceleration) {
    (void)c, (void)t, (void)param, (void)angle, (void)speed, (void)acceleration;
}
double nh_circuit_torque(const nh_circuit *c, nh_time t, int param) {
    (void)c, (void)t, (void)param;
    return 0;
}
double nh_circuit_impulse(nh_circuit *c, nh_time t, int param) {
    (void)c, (void)t, (void)param;
    return 0;
}

/* Nobody asks this circuit for a current. */
double nh_circuit_henries(const nh_circuit *c, nh_time t, int param) {
    (void)c, (void)t, (void)param;
    return 0;
}
double nh_circuit_amps(nh_circuit *c, nh_time t, int param) {
    (void)c, (void)t, (void)param;
    return NAN;
}

/* ------------------------------------------------------------ measurements */

void nh_circuit_reset_stats(nh_circuit *c, nh_time t) {
    measure(c, t);
    for (int i = 0; i < fake_net_count; i++) {
        double v = volts_at(c, i, t);
        meters_of(c)[i] = (meter){t, v, v, 0, 0, 0, meters_of(c)[i].before + meters_of(c)[i].volt_seconds};
    }
    for (int i = 0; i < fake_pin_count; i++) {
        const fake_pin *p = &fake_pins[i];
        over_of(c)[i] = p->supply < 0 ? 0 : volts_at(c, p->net, t) - volts_at(c, p->supply, t);
    }
    for (int i = 0; i < fake_part_count; i++) {
        part_meter *m = parts_of(c) + i;
        m->coulombs = m->peak_amps = m->peak_volts = m->joules = m->peak_watts = 0;
    }
}

/* A number for every field, which says where it was. */
static void put_labels(nh_net_stats *nets, nh_pin_stats *pins, nh_part_stats *parts, nh_supply_stats *supply) {
    *supply = (nh_supply_stats){.coulombs = 1, .peak_amps = 2, .joules = 3, .peak_at = 4};
    for (int i = 0; i < fake_part_count; i++) {
        double n = 100 * i;
        parts[i] = (nh_part_stats){.coulombs = n + 1,
                                   .peak_amps = n + 2,
                                   .peak_volts = n + 3,
                                   .joules = n + 4,
                                   .peak_watts = n + 5,
                                   .together = n + 6,
                                   .together_with = i,
                                   .together_seconds = n + 8,
                                   .together_amps = n + 9,
                                   .together_joules = n + 10,
                                   .loose_seconds = n + 11,
                                   .loose_from = n + 12,
                                   .loose_volts = n + 13,
                                   .loose_across = n + 14,
                                   .loose_on = 1,
                                   .gate_volts = n + 16,
                                   .beside_coulombs = n + 17,
                                   .beside_amps = n + 18,
                                   .beside_volts = n + 19};
    }
    for (int i = 0; i < fake_pin_count; i++) {
        double n = 100 * i;
        pins[i] = (nh_pin_stats){.min = n + 1,
                                 .max = n + 2,
                                 .over_supply = n + 3,
                                 .drive_amps = n + 4,
                                 .clamp_amps = n + 5,
                                 .clamp_sustained_amps = n + 6,
                                 .clamp_coulombs = n + 7,
                                 .doubtful = n + 8,
                                 .apart = i ? n + 9 : 0,
                                 .apart_from = i > 1 ? 0 : -1};
    }
    for (int i = 0; i < fake_net_count; i++) {
        double n = 100 * i;
        nets[i] = (nh_net_stats){.min = n + 1,
                                 .max = n + 2,
                                 .volt_seconds = n + 3,
                                 .last = n + 4,
                                 .settled_at = i ? n + 5 : NAN,
                                 .settled_min = n + 6,
                                 .settled_max = n + 7,
                                 .lowest_high = i ? n + 8 : NAN,
                                 .highest_low = i ? n + 9 : NAN,
                                 .rise = n + 10,
                                 .fall = n + 11,
                                 .rises = n + 12,
                                 .falls = n + 13,
                                 .swings = n + 19,
                                 .work = n + 14,
                                 .fights = i ? n + 15 : 0,
                                 .fought = n + 16,
                                 .fight_seconds = n + 17,
                                 .fight_from = n + 18,
                                 .fight_high = i ? 1 : 0,
                                 .fight_low = 0,
                                 .held_min = n + 23,
                                 .held_max = n + 24,
                                 .fight_volts = n + 21,
                                 .fight_amps = n + 22};
    }
}

void nh_circuit_stats(const nh_circuit *c, nh_time t, nh_net_stats *nets, nh_pin_stats *pins, nh_part_stats *parts,
                      nh_supply_stats *supply) {
    if (fake_labelled) {
        put_labels(nets, pins, parts, supply);
        return;
    }
    size_t size = nh_circuit_size();
    _Alignas(16) uint8_t copy[size];
    nh_circuit *then = (nh_circuit *)(void *)copy;
    memcpy(copy, c, size);
    measure(then, t);
    for (int i = 0; i < fake_net_count; i++) {
        const meter *m = meters_of(then) + i;
        nets[i] = (nh_net_stats){.min = m->min,
                                 .max = m->max,
                                 .held_min = m->min,
                                 .held_max = m->max,
                                 .volt_seconds = m->volt_seconds,
                                 .last = volts_at(c, i, t),
                                 .settled_at = NAN,
                                 .lowest_high = NAN,
                                 .highest_low = NAN,
                                 .rises = m->rises,
                                 .falls = m->falls};
    }
    for (int i = 0; i < fake_pin_count; i++) {
        const meter *m = meters_of(then) + fake_pins[i].net;
        pins[i] = (nh_pin_stats){.min = m->min, .max = m->max, .over_supply = over_of(then)[i]};
    }
    *supply = (nh_supply_stats){0, 0, 0, 0};
    for (int i = 0; i < fake_part_count; i++) {
        const part_meter *m = parts_of(then) + i;
        parts[i] = (nh_part_stats){.coulombs = m->coulombs,
                                   .peak_amps = m->peak_amps,
                                   .peak_volts = m->peak_volts,
                                   .joules = m->joules,
                                   .peak_watts = m->peak_watts};
        supply->coulombs += m->coulombs;
        supply->peak_amps += m->peak_amps;
        supply->joules += m->joules;
    }
}

void nh_circuit_open(nh_circuit *c, nh_time t, int slot, int net) {
    window *w = &c->windows[slot];
    w->net = net;
    w->min = w->max = volts_at(c, net, t);
}

void nh_circuit_close(nh_circuit *c, nh_time t, int slot, double *min, double *max) {
    window *w = &c->windows[slot];
    double v = volts_at(c, w->net, t);
    *min = fmin(w->min, v);
    *max = fmax(w->max, v);
    memset(w, 0, sizeof *w);
    w->net = -1;
}

double nh_circuit_coulombs(const nh_circuit *c, nh_time t, int part) {
    const part_meter *m = parts_of(c) + part;
    return m->total + m->amps * (double)(t - m->until) * 1e-12;
}

double nh_circuit_joules(const nh_circuit *c, nh_time t, int part) {
    const part_meter *m = parts_of(c) + part;
    int supply = fake_parts[part].supply;
    double v = supply < 0 ? 0 : 0.5 * (volts_at(c, supply, m->until) + volts_at(c, supply, t));
    return m->joules + m->amps * v * (double)(t - m->until) * 1e-12;
}

void nh_circuit_count(const nh_circuit *c, int net, double *rises, double *falls) {
    *rises = meters_of(c)[net].rises;
    *falls = meters_of(c)[net].falls;
}

void nh_circuit_trace(nh_circuit *c, nh_time t, int net, bool on) {
    (void)t;
    traced_of(c)[net] = on;
}

/* Its nets stay where they are put. */
void nh_circuit_rest(const nh_circuit *c, nh_time t, int net, void (*point)(void *to, nh_time t, double volts),
                     void *to) {
    point(to, t, nh_circuit_volts(c, t, net));
}

/* It has no transistors. */
int nh_circuit_strained(void) {
    return 0;
}

void nh_circuit_strains(const nh_circuit *c, nh_time t, nh_strain *out) {
    (void)c;
    (void)t;
    (void)out;
}

/* All of it costs next to nothing. */
uint64_t nh_circuit_work(const nh_circuit *c) {
    (void)c;
    return 0;
}

const char *nh_circuit_error(const nh_circuit *c) {
    static char text[120];
    if (!c->wrong) {
        return NULL;
    }
    if (c->wrong == 2) {
        return "the fake circuit has no room for so many changes at a time";
    }
    snprintf(text, sizeof text, "no solution for `%s`", fake_net_names[c->wrong / 4]);
    return text;
}
