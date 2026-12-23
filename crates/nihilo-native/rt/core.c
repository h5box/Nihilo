/* core.c - devices, the order of events, models and their services.
 *
 * run_device() takes the earliest thing that is due and handles exactly this
 * one, because it may make something else due, at the same moment included. The
 * order at equal times is that of nh_due and, within one of its kinds, that of
 * the numbers of expectations, stimuli, parts and pins.
 *
 * The processor core is the only thing that works ahead. It is let go up to the
 * next event and stops there at the first point where anyone could notice. */
#include "core.h"

#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* What one pin is told by its part; the circuit forgets it with the supply. */
enum { OUT = 3, PULL = 3 << 2, LOADED = 1 << 4 };

/* A wake-up of a part, or the hold time of SDA at one of its ports. */
typedef struct alarm_info {
    int part, port;
} alarm_info;

nh_layout nh_at;
int nh_nodes;
int nh_chain = -1;
bool nh_backwards;
nh_place nh_here;
bool nh_witness;

static uint8_t *blocks; /* of all devices */
static alarm_info *alarm_infos;
static bool looking; /* inside frame() */

/* ------------------------------------------------------------------ layout */

static void *need(void *memory) {
    if (!memory) {
        nh_die("out of memory");
    }
    return memory;
}

/* Takes the next piece of a block. */
static size_t take(size_t *end, size_t count, size_t size) {
    size_t start = (*end + 63) & ~(size_t)63;
    *end = start + count * size;
    return start;
}

/* SDA before the wake-up, both in the order of parts. */
static void number_alarms(void) {
    alarm_infos = need(calloc((size_t)(nh_board.parts + nh_board.ports + 1), sizeof *alarm_infos));
    nh_at.alarm_of = need(calloc((size_t)nh_board.parts + 1, sizeof(int)));
    for (int part = 0; part < nh_board.parts; part++) {
        const nh_part_info *info = &nh_parts[part];
        for (int i = 0; i < info->ports; i++) {
            alarm_infos[nh_at.alarm_count++] = (alarm_info){part, info->first_port + i};
        }
        nh_at.alarm_of[part] = nh_at.alarm_count;
        if (info->model) {
            alarm_infos[nh_at.alarm_count++] = (alarm_info){part, -1};
        }
    }
}

void nh_lay_out(void) {
    size_t end = 0;
    number_alarms();
    take(&end, 1, sizeof(nh_device));
    nh_at.parts = take(&end, (size_t)nh_board.parts, sizeof(nh_part));
    nh_at.knobs = take(&end, (size_t)nh_board.knobs, sizeof(nh_knob));
    nh_at.buses = take(&end, (size_t)nh_board.ports, sizeof(nh_bus));
    nh_at.alarms = take(&end, (size_t)nh_at.alarm_count, sizeof(nh_time));
    nh_at.values = take(&end, (size_t)nh_board.values, sizeof(double));
    nh_at.outs = take(&end, (size_t)nh_board.pins, 1);
    nh_at.circuit = take(&end, 1, nh_circuit_size());
    nh_at.states = need(calloc((size_t)nh_board.parts + 1, sizeof(size_t)));
    for (int part = 0; part < nh_board.parts; part++) {
        const nh_model *m = nh_parts[part].model;
        nh_at.states[part] = take(&end, 1, m ? m->state_size : 0);
        nh_at.cpu = part == nh_board.mcu ? nh_at.states[part] : nh_at.cpu;
    }
    nh_at.size = take(&end, 0, 0);
}

void nh_make_devices(int nodes) {
    nh_nodes = nodes;
    blocks = need(aligned_alloc(64, nh_at.size * (size_t)nodes));
    memset(blocks, 0, nh_at.size * (size_t)nodes);
    nh_make_tapes(nodes);
}

nh_device *nh_device_at(int node) {
    return (nh_device *)(blocks + (size_t)node * nh_at.size);
}

static nh_time *alarms_of(const nh_device *d) {
    return (nh_time *)((uint8_t *)(uintptr_t)d + nh_at.alarms);
}

static uint8_t *outs_of(nh_device *d) {
    return (uint8_t *)d + nh_at.outs;
}

static nh_device *device_of(const nh_part *p) {
    return (nh_device *)((uint8_t *)(uintptr_t)(p - p->index) - nh_at.parts);
}

/* ------------------------------------------------------- troubles and tests */

static char trouble[600];
static bool unsolved;

void nh_give_up(const nh_device *d, const char *format, ...) {
    if (*trouble) {
        return;
    }
    int used = nh_nodes > 1 ? snprintf(trouble, sizeof trouble, "node %d: ", d->node) : 0;
    va_list list;
    va_start(list, format);
    vsnprintf(trouble + used, sizeof trouble - (size_t)used, format, list);
    va_end(list);
}

const char *nh_trouble(void) {
    return *trouble ? trouble : NULL;
}

bool nh_unsolved(void) {
    return unsolved;
}

void nh_recover(void) {
    *trouble = 0;
    unsolved = false;
}

void nh_die(const char *format, ...) {
    va_list list;
    va_start(list, format);
    vfprintf(stderr, format, list);
    va_end(list);
    fputc('\n', stderr);
    exit(2);
}

void nh_testify(nh_device *d, nh_due due, nh_saw what, int part, int detail) {
    nh_seen seen = {nh_time_of(d), d->node, (uint8_t)due, (uint8_t)what, (uint16_t)part, detail, 0};
    nh_add(nh_tape_at(d, NH_SEEN), &seen, sizeof seen);
}

/* -------------------------------------------------------------------- time */

/* Alarms are few, and most changes do not need the search. */
static void set_alarm(nh_device *d, int alarm, nh_time t) {
    nh_time *alarms = alarms_of(d), was = alarms[alarm], *due = &d->due[NH_WAKE];
    alarms[alarm] = t;
    if (t <= *due) {
        *due = t;
    } else if (was == *due) {
        *due = NH_NEVER;
        for (int i = 0; i < nh_at.alarm_count; i++) {
            *due = alarms[i] < *due ? alarms[i] : *due;
        }
    }
    nh_core_due(d, t);
}

void nh_bus_alarm(nh_device *d, int port, nh_time t) {
    const nh_port_info *info = &nh_ports[port];
    const nh_part_info *part = &nh_parts[info->part];
    set_alarm(d, nh_at.alarm_of[info->part] - part->ports + port - part->first_port, t);
}

void nh_disturbed(nh_device *d) {
    d->stale = true;
    nh_core_halt(d);
}

static void ask_circuit(nh_device *d) {
    nh_circuit *c = nh_circuit_at(d);
    nh_enter(-1, "the circuit");
    d->due[NH_CIRCUIT] = nh_circuit_next(c);
    d->stale = false;
    const char *error = nh_circuit_error(c);
    if (error && !*trouble) {
        unsolved = true;
        nh_give_up(d, "%s", error);
    }
}

/* Nearly always it is the circuit. */
static inline bool circuit_first(const nh_device *d) {
    nh_time t = d->due[NH_CIRCUIT];
    return t < d->due[NH_CLOSE] && t < d->due[NH_STORY] && t <= d->due[NH_WAKE] && t <= d->due[NH_OPEN];
}

static nh_due first_due(const nh_device *d) {
    nh_due first = 0;
    for (nh_due i = 1; i < NH_DUES; i++) {
        first = d->due[i] < d->due[first] ? i : first;
    }
    return first;
}

static inline nh_due earliest(nh_device *d) {
    if (d->stale) {
        ask_circuit(d);
    }
    return circuit_first(d) ? NH_CIRCUIT : first_due(d);
}

/* ---------------------------------------------------------- models at work */

/* What a part has told its pins is gone with its supply. */
static void forget_part(nh_device *d, int part) {
    const nh_part_info *info = &nh_parts[part];
    memset(outs_of(d) + info->first_pin, 0, (size_t)info->pins);
    for (int i = info->first_port; i < info->first_port + info->ports; i++) {
        memset(nh_bus_at(d, i), 0, sizeof(nh_bus));
        nh_bus_alarm(d, i, NH_NEVER);
    }
    if (info->model) {
        set_alarm(d, nh_at.alarm_of[part], NH_NEVER);
    }
}

static void look(nh_device *d, int part, nh_frame *out) {
    const nh_model *m = nh_parts[part].model;
    nh_enter(part, "frame()");
    looking = true;
    m->frame(nh_part_at(d, part), nh_state_at(d, part), out);
    looking = false;
    if ((size_t)out->width * out->height * (out->rgb ? 3 : 1) > NH_FRAME_BYTES) {
        nh_die("`%s`: a picture of %d x %d pixels is too large", nh_parts[part].path, out->width, out->height);
    }
}

bool nh_picture(nh_device *d, int part, nh_frame *out) {
    static uint8_t pixels[NH_FRAME_BYTES];
    const nh_part *p = nh_part_at(d, part);
    memset(pixels, 0, sizeof pixels);
    *out = (nh_frame){p->width, p->height, p->rgb, pixels};
    if (p->on) {
        look(d, part, out);
    }
    return out->width > 0 && out->height > 0;
}

int nh_lit(const nh_frame *f) {
    int lit = 0, channels = f->rgb ? 3 : 1;
    for (int i = 0; i < f->width * f->height; i++) {
        const uint8_t *pixel = f->pixels + i * channels;
        lit += pixel[0] || (f->rgb && (pixel[1] || pixel[2]));
    }
    return lit;
}

/* The size of the black picture that a display shows when it is off again. */
static void measure_picture(nh_device *d, int part) {
    nh_part *p = nh_part_at(d, part);
    nh_frame f;
    nh_picture(d, part, &f);
    p->width = f.width;
    p->height = f.height;
    p->rgb = f.rgb;
}

static void power(nh_device *d, int part, bool on) {
    const nh_model *m = nh_parts[part].model;
    nh_part *p = nh_part_at(d, part);
    void *state = nh_state_at(d, part);
    nh_saw_it(d, NH_CIRCUIT, on ? NH_SAW_ON : NH_SAW_OFF, part, 0);
    p->on = on;
    p->missed = false;
    forget_part(d, part);
    if (!m) {
        return;
    }
    if (on) {
        memset(state, 0, m->state_size);
    }
    if (part == nh_board.mcu) {
        nh_core_power(d);
    }
    if (m->power) {
        nh_enter(part, "power()");
        m->power(p, state, on);
        nh_core_settle(d, part);
    }
    if (on && m->frame) {
        measure_picture(d, part);
    }
}

/* Where the core is when an edge comes to its chip. */
static enum { HERE, BEHIND, LOOKING } core_is;
static bool sent_back; /* the chip wants the edge when the core is there */

bool nh_core_waits(void) {
    sent_back = core_is != HERE;
    return !sent_back;
}

/* False if the chip has sent it back. */
static bool hears(nh_device *d, int part, int pin, bool high) {
    const nh_part_info *info = &nh_parts[part];
    nh_enter(part, "edge()");
    info->model->edge(nh_part_at(d, part), nh_state_at(d, part), pin - info->first_pin, high);
    if (sent_back) {
        sent_back = false;
        return false;
    }
    nh_core_settle(d, part);
    return true;
}

static bool edge(nh_device *d, int part, int pin, bool high) {
    const nh_part_info *info = &nh_parts[part];
    if (!info->model || !nh_part_at(d, part)->on) {
        return true;
    }
    nh_saw_it(d, NH_CIRCUIT, NH_SAW_EDGE, part, (pin - info->first_pin) * 2 + high);
    if (info->model->edge && !hears(d, part, pin, high)) {
        return false;
    }
    for (int i = info->first_port; i < info->first_port + info->ports; i++) {
        nh_bus_edge(d, i, pin, high);
    }
    return true;
}

/* The first of the alarms that come next. */
static int next_alarm(const nh_device *d) {
    const nh_time *alarms = alarms_of(d);
    int i = 0;
    while (alarms[i] != d->due[NH_WAKE]) {
        i++;
    }
    return i;
}

static void wake(nh_device *d) {
    int i = next_alarm(d);
    int part = alarm_infos[i].part, port = alarm_infos[i].port;
    set_alarm(d, i, NH_NEVER);
    if (port >= 0) {
        nh_saw_it(d, NH_WAKE, NH_SAW_SDA, part, port);
        nh_bus_hold_over(d, port);
        return;
    }
    nh_saw_it(d, NH_WAKE, NH_SAW_WAKE, part, 0);
    if (!nh_parts[part].model->wake) {
        nh_die("`%s`: asks to be woken, but has no wake()", nh_parts[part].path);
    }
    nh_enter(part, "wake()");
    nh_parts[part].model->wake(nh_part_at(d, part), nh_state_at(d, part));
    nh_core_settle(d, part);
}

void nh_turn(nh_device *d, int knob, double value) {
    int part = nh_knobs[knob].part, index = knob - nh_parts[part].first_knob;
    const nh_model *m = nh_parts[part].model;
    nh_saw_it(d, NH_STORY, NH_SAW_TURN, part, index);
    if (m && m->stimulus && nh_part_at(d, part)->on) {
        nh_enter(part, "stimulus()");
        m->stimulus(nh_part_at(d, part), nh_state_at(d, part), index, value);
        nh_core_settle(d, part);
    }
}

/* At time 0 a terminal without a supply is not on yet; it gets what was typed
 * then as soon as it is. */
void nh_type(nh_device *d, int part, const uint8_t *bytes, size_t count) {
    const nh_part_info *info = &nh_parts[part];
    nh_part *p = nh_part_at(d, part);
    for (size_t i = 0; i < count; i++) {
        if (p->on) {
            nh_saw_it(d, NH_STORY, NH_SAW_TYPE, part, bytes[i]);
            nh_enter(part, "console()");
            info->model->console(p, nh_state_at(d, part), bytes[i]);
            nh_core_settle(d, part);
            nh_breathe();
        } else if (!info->supplied) {
            nh_post(d, d->now + 1, part, bytes[i]);
        }
    }
    static const char lost[] = "off, so nobody reads what is typed";
    if (!p->on && info->supplied && !p->missed) {
        p->missed = true;
        nh_log(d, d->now, part, false, lost, sizeof lost - 1);
    }
}

/* What the circuit does by itself when a supply goes. */
static void let_go(nh_device *d, int pin) {
    nh_circuit *c = nh_circuit_at(d);
    int told = outs_of(d)[pin];
    if (told & OUT) {
        nh_circuit_drive(c, d->now, pin, NH_Z);
    }
    if (told & PULL) {
        nh_circuit_pull(c, d->now, pin, NH_Z);
    }
    if (told & LOADED) {
        nh_circuit_load(c, d->now, pin, 0);
    }
    if (told) {
        nh_disturbed(d);
    }
}

/* As if the supply had gone and come back, for the chip alone. */
void nh_hold(nh_device *d, bool hold) {
    int part = nh_board.mcu;
    const nh_part_info *info = &nh_parts[part];
    if (d->held == hold) {
        return;
    }
    d->held = hold;
    if (!nh_part_at(d, part)->on) {
        return;
    }
    for (int pin = info->first_pin; pin < info->first_pin + info->pins; pin++) {
        let_go(d, pin);
    }
    power(d, part, false);
    power(d, part, true);
    for (int pin = info->first_pin; pin < info->first_pin + info->pins; pin++) {
        if (nh_pins[pin].input && nh_circuit_level(nh_circuit_at(d), pin)) {
            edge(d, part, pin, true);
        }
    }
}

/* ---------------------------------------------------------------- the loop */

/* What is handled while translated code is under way concerns other parts. An event of the
 * circuit for the chip waits here until the core has come to it and has left its registers in
 * order. A chip may take an edge without that, see nh_core_lags(), unless the core looks at
 * registers on its way: an edge changes what it sees. */
static struct {
    bool waits;
    nh_event event;
} aside;

/* Nobody else looks on when an edge may come again. */
static bool may_lag(nh_device *d, const nh_event *e) {
    return e->kind == NH_EV_EDGE && core_is == BEHIND && !nh_witness && nh_cpu_at(d)->lags;
}

/* False if the event has to wait. */
static bool happens(nh_device *d, const nh_event *e) {
    int part = e->kind == NH_EV_POWER ? e->index : nh_pins[e->index].part;
    if (core_is != HERE && part == nh_board.mcu && !may_lag(d, e)) {
        return false;
    }
    if (e->kind == NH_EV_EDGE) {
        return edge(d, part, e->index, e->high);
    }
    power(d, part, e->high);
    return true;
}

/* What the circuit has to tell about the present moment. */
static void listen(nh_device *d) {
    nh_event e;
    while (nh_circuit_event(nh_circuit_at(d), &e)) {
        if (!happens(d, &e)) {
            aside.waits = true;
            aside.event = e;
            return;
        }
    }
}

/* The same after something has waited for the core, which may go on waiting. */
static void listen_again(nh_device *d) {
    if (happens(d, &aside.event)) {
        aside.waits = false;
        listen(d);
    }
}

static void circuit_due(nh_device *d) {
    nh_enter(-1, "the circuit");
    nh_circuit_advance(nh_circuit_at(d), d->now);
    d->stale = true;
    listen(d);
}

static inline void handle(nh_device *d, nh_due due) {
    static void (*const others[NH_DUES])(nh_device *) = {
        [NH_CLOSE] = nh_check_close, [NH_STORY] = nh_story_due, [NH_WAKE] = wake, [NH_OPEN] = nh_check_open};
    if (due == NH_CIRCUIT) {
        circuit_due(d);
    } else {
        others[due](d);
    }
}

/* Whoever has so much to do in so little time does not get on: a model that wants
 * to be woken at once each time it is woken, or a picosecond later. What a
 * scenario holds comes to an end by itself. */
static bool crowded(nh_device *d, nh_due due, nh_time t) {
    if (due != NH_CIRCUIT && due != NH_WAKE) {
        return false;
    }
    if (t - d->counting > 10 * NH_US) {
        d->counting = t;
        d->events = 0;
    }
    return ++d->events > 1000000;
}

static void give_up(nh_device *d, nh_due due) {
    char many[80];
    snprintf(many, sizeof many, "a million events within 10 us, the last at %.12g s", (double)d->now / NH_S);
    if (due == NH_CIRCUIT) {
        nh_give_up(d, "%s, and the circuit has more to come", many);
        return;
    }
    const char *path = nh_parts[alarm_infos[next_alarm(d)].part].path;
    nh_give_up(d, "%s, and `%s` wants to be woken again", many, path);
}

/* One thing that is due. False if it is one too many. */
static inline bool handled(nh_device *d, nh_due due) {
    nh_time t = d->due[due];
    if (t < d->now) {
        nh_die("%s asks for a moment that is over", due == NH_CIRCUIT ? "the circuit" : "the runtime");
    }
    if (crowded(d, due, t)) {
        give_up(d, due);
        return false;
    }
    d->now = d->acted = t;
    handle(d, due);
    return true;
}

static nh_time limit; /* of the run under way */

static bool of_others(const nh_device *d, nh_due due) {
    return due == NH_CIRCUIT || (due == NH_WAKE && alarm_infos[next_alarm(d)].part != nh_board.mcu);
}

nh_time nh_meanwhile(nh_device *d, nh_time here, nh_time reach, bool looks) {
    if (aside.waits && here < d->now) {
        return d->now;
    }
    core_is = looks ? LOOKING : BEHIND;
    if (aside.waits) {
        listen_again(d);
    }
    nh_time end = reach < limit ? reach : limit, stop = 0;
    while (!aside.waits) {
        nh_breathe();
        nh_due due = earliest(d);
        stop = d->due[due] < limit ? d->due[due] : limit;
        if (d->due[due] > end || *trouble || !of_others(d, due) || !handled(d, due)) {
            break;
        }
    }
    core_is = HERE;
    return *trouble ? 0 : stop;
}

static void run_device(nh_device *d, nh_time until) {
    limit = until;
    for (;; nh_breathe()) {
        if (aside.waits) {
            listen_again(d);
        }
        nh_due due = earliest(d);
        nh_time t = d->due[due], stop = t < until ? t : until;
        if (*trouble) {
            return;
        }
        if (d->awake && d->reach < stop) {
            nh_core_run(d, stop);
            continue;
        }
        if (t > until) {
            break;
        }
        if (!handled(d, due)) {
            return;
        }
    }
    d->now = until;
}

/* Devices that talk go on in turns. One begins with the first thing that any of
 * them has to do and is a little shorter than a letter takes, so what is sent in
 * it arrives after it, in whatever order they take their turns. */
static nh_time end_of_turn(nh_time until) {
    if (nh_chain < 0 || nh_nodes == 1) {
        return until;
    }
    nh_time first = until;
    for (int i = 0; i < nh_nodes; i++) {
        nh_device *d = nh_device_at(i);
        nh_time t = d->due[earliest(d)];
        t = d->awake && d->reach < t ? d->reach : t;
        first = t < first ? t : first;
    }
    nh_time end = first + NH_LINK_DELAY - 1;
    return end < until ? end : until;
}

bool nh_run(nh_time until) {
    nh_time end;
    do {
        end = end_of_turn(until);
        for (int i = 0; i < nh_nodes; i++) {
            run_device(nh_device_at(nh_backwards ? nh_nodes - 1 - i : i), end);
        }
    } while (end < until && !nh_trouble());
    return !nh_trouble();
}

/* ------------------------------------------------------------------- start */

void nh_start(nh_device *d, const nh_setup *s) {
    double *params = need(malloc(((size_t)nh_board.params + 1) * sizeof(double)));
    memcpy(params, s->params, (size_t)nh_board.params * sizeof(double));
    memcpy(nh_values_at(d), s->values, (size_t)nh_board.values * sizeof(double));
    for (int i = 0; i < NH_DUES; i++) {
        d->due[i] = NH_NEVER;
    }
    d->next_look = d->end = NH_NEVER;
    d->sp_min = UINT32_MAX;
    d->ambient.from = d->ambient.to = s->ambient;
    for (int i = 0; i < nh_board.parts; i++) {
        nh_part_at(d, i)->index = i;
    }
    for (int i = 0; i < nh_at.alarm_count; i++) {
        alarms_of(d)[i] = NH_NEVER;
    }
    for (int i = 0; i < nh_board.knobs; i++) {
        nh_knob *k = nh_knob_at(d, i);
        k->base.from = k->base.to = s->knobs[i];
        k->pulse_end = k->tick = NH_NEVER;
        k->follows = nh_knobs[i].follows;
        for (int b = 0; b < nh_knobs[i].binds; b++) {
            params[nh_binds[nh_knobs[i].first_bind + b]] = nh_knob_now(d, i);
        }
    }
    nh_enter(-1, "the circuit");
    nh_circuit_start(nh_circuit_at(d), s->fidelity, params, s->ambient);
    d->stale = true;
    free(params);
}

/* ---------------------------------------------------------------- services */

static nh_device *acting(const nh_part *p, const char *service) {
    if (looking) {
        nh_die("`%s`: frame() only looks; it must not call %s()", nh_parts[p->index].path, service);
    }
    return device_of(p);
}

/* Number of one of the part's own things among those of all parts. */
static int numbered(const nh_part *p, const char *service, int index, int first, int count) {
    if (index < 0 || index >= count) {
        nh_die("`%s`: %s() for number %d of %d", nh_parts[p->index].path, service, index, count);
    }
    return first + index;
}

static int pin_number(const nh_part *p, const char *service, int pin) {
    const nh_part_info *info = &nh_parts[p->index];
    return numbered(p, service, pin, info->first_pin, info->pins);
}

static double finite(const nh_part *p, const char *service, double value) {
    if (!isfinite(value)) {
        nh_die("`%s`: %s() with a value that is not a number", nh_parts[p->index].path, service);
    }
    return value;
}

nh_time nh_now(const nh_part *p) {
    return nh_time_of(device_of(p));
}

void nh_wake_at(nh_part *p, nh_time t) {
    nh_device *d = acting(p, "nh_wake_at");
    nh_time now = nh_time_of(d);
    if (p->on) {
        set_alarm(d, nh_at.alarm_of[p->index], t < now ? now : t);
    }
}

/* Remembers what a pin was told; false when it is told the same again. */
static bool tell(nh_device *d, int pin, int mask, int bits) {
    uint8_t *told = &outs_of(d)[pin], was = *told;
    *told = (uint8_t)((was & ~mask) | bits);
    return *told != was;
}

void nh_put(nh_device *d, int pin, nh_out out) {
    if (out == NH_HIGH && nh_pins[pin].open_drain) {
        out = NH_Z;
    }
    if (tell(d, pin, OUT, out)) {
        nh_circuit_drive(nh_circuit_at(d), nh_time_of(d), pin, out);
        nh_disturbed(d);
    }
}

void nh_drive(nh_part *p, int pin, nh_out out) {
    nh_device *d = acting(p, "nh_drive");
    int n = pin_number(p, "nh_drive", pin);
    if (p->on) {
        nh_put(d, n, out);
    }
}

void nh_pull(nh_part *p, int pin, nh_out pull) {
    nh_device *d = acting(p, "nh_pull");
    int n = pin_number(p, "nh_pull", pin);
    if (p->on && tell(d, n, PULL, pull << 2)) {
        nh_circuit_pull(nh_circuit_at(d), nh_time_of(d), n, pull);
        nh_disturbed(d);
    }
}

void nh_load(nh_part *p, int pin, double amps) {
    nh_device *d = acting(p, "nh_load");
    int n = pin_number(p, "nh_load", pin);
    finite(p, "nh_load", amps);
    if (p->on) {
        tell(d, n, LOADED, LOADED);
        nh_circuit_load(nh_circuit_at(d), nh_time_of(d), n, amps);
        nh_disturbed(d);
    }
}

void nh_tune(nh_part *p, int param, double value) {
    nh_device *d = acting(p, "nh_tune");
    const nh_part_info *info = &nh_parts[p->index];
    int n = numbered(p, "nh_tune", param, info->first_param, info->params);
    finite(p, "nh_tune", value);
    if (p->on) {
        nh_time now = nh_time_of(d);
        nh_circuit_param(nh_circuit_at(d), now, n, value, now, true);
        nh_disturbed(d);
    }
}

bool nh_level(nh_part *p, int pin) {
    int n = pin_number(p, "nh_level", pin);
    if (!nh_pins[n].input) {
        nh_die("`%s`: nh_level() for pin %d, which has no input", nh_parts[p->index].path, pin);
    }
    return p->on && nh_circuit_level(nh_circuit_at(device_of(p)), n);
}

double nh_volts(nh_part *p, int pin) {
    nh_device *d = device_of(p);
    int n = pin_number(p, "nh_volts", pin);
    return nh_circuit_volts(nh_circuit_at(d), nh_time_of(d), nh_pins[n].net);
}

double nh_stimulus(nh_part *p, int index) {
    const nh_part_info *info = &nh_parts[p->index];
    return nh_knob_now(device_of(p), numbered(p, "nh_stimulus", index, info->first_knob, info->knobs));
}

double nh_param(nh_part *p, int index) {
    const nh_part_info *info = &nh_parts[p->index];
    return nh_values_at(device_of(p))[numbered(p, "nh_param", index, info->first_value, info->values)];
}

double nh_ambient(nh_part *p) {
    nh_device *d = device_of(p);
    return nh_circuit_ambient_now(nh_circuit_at(d), nh_time_of(d));
}

int nh_node(const nh_part *p) {
    return device_of((nh_part *)(uintptr_t)p)->node;
}

void nh_console(nh_part *p, uint8_t byte) {
    nh_device *d = acting(p, "nh_console");
    nh_add(nh_console_at(d, p->index), &byte, 1);
    nh_check_text(d, p->index);
    if (p->index == nh_chain && d->node + 1 < nh_nodes) {
        nh_device *next = nh_device_at(d->node + 1);
        nh_post(next, nh_time_of(d) + NH_LINK_DELAY, p->index, byte);
        nh_story_next(next);
    }
}

static void say(nh_part *p, bool fault, const char *format, va_list list) {
    char text[500];
    nh_device *d = acting(p, fault ? "nh_fault" : "nh_note");
    if (fault && !nh_first_time(d, p->index, format)) {
        return;
    }
    vsnprintf(text, sizeof text, format, list);
    nh_log(d, nh_time_of(d), p->index, fault, text, strlen(text));
}

void nh_note(nh_part *p, const char *format, ...) {
    va_list list;
    va_start(list, format);
    say(p, false, format, list);
    va_end(list);
}

void nh_fault(nh_part *p, const char *format, ...) {
    va_list list;
    va_start(list, format);
    say(p, true, format, list);
    va_end(list);
}
