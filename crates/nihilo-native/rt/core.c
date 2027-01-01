/* core.c - devices, the order of events, models and their services.
 *
 * run_device() takes the earliest thing that is due and handles exactly this
 * one, because it may make something else due, at the same moment included. The
 * order at equal times is that of nh_due and, within one of its kinds, that of
 * the numbers of expectations, stimuli, parts and pins.
 *
 * Processor cores are the only things that work ahead. One is let go up to the
 * next event and stops there at the first point where anyone could notice.
 *
 * Of several cores the one that is furthest behind goes on, at equal times the first in the order
 * of the parts, and only until it is no longer that. So whatever they do that others can notice
 * they do in the order of time. A core that waits in a loop, or does nothing that can be noticed
 * for some cycles, lets the others have their turns until then at once. */
#include "core.h"

#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* For what is done at each of many events. */
#define HOT static inline __attribute__((always_inline))

/* What one pin is told by its part; the circuit forgets it with the supply. */
enum { OUT = 3, PULL = 3 << 2, LOADED = 1 << 4, HELD = 1 << 5, RAISED = 1 << 6, HUNG = 1 << 7 };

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

static const char at_circuit[] = "the circuit";

/* What an edge at a pin leads to. */
typedef struct ear {
    enum {
        CHIP, /* it is one of a chip, which has an edge() and is no I2C target */
        WIRE, /* it is SCL or SDA of one I2C target, and nothing else hears of it */
        ELSE,
    } kind;
    bool clock;               /* it is SCL */
    int part, pin;            /* its number in there */
    int core;                 /* of the part, or -1 */
    size_t self, state, wire; /* where part and target lie in a device */
    void (*edge)(nh_part *, void *, int, bool);
    const char *path;
    int port;  /* of the target */
    int words; /* nh_talk_words() */
} ear;

static uint8_t *blocks; /* of all devices */
static alarm_info *alarm_infos;
static ear *ears;    /* by pin */
static bool looking; /* inside frame() */

/* Where a core is when something happens: in order, or on its way, with its registers in the
 * hands of translated code that waits for others; or set aside, in order but behind. */
typedef enum { HERE, BEHIND, LOOKING, ASIDE_BEHIND, ASIDE_LOOKING } place;
static place *places; /* by core */
static inline bool is_aside(int core) {
    return places[core] >= ASIDE_BEHIND;
}

/* Cores that wait at the same time lie upon each other: whoever has something to do has to come out from under all
 * that came later, and those have to begin their wait anew. For more than so many that is most of the work. The next
 * one is set aside then: its registers are put in order, and until `asleep_until` there is nothing in its loop that
 * anybody could notice. What does concern it finds it brought up to that moment. */
#define LAYERS 2
static int layers;
static nh_time *aside_until; /* by core: it goes on then, */
static nh_time *wanted;      /* and before this it is not set aside again */

/* Cores of which the earliest turn is kept beside each one's own: sixty that wait for something at once take turns
 * every few cycles. */
#define SIDE_BY_SIDE 8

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

/* The target that has this pin, or -1 if it is not exactly one. */
static int only_target(const nh_part_info *info, int pin) {
    int found = -1, count = 0;
    for (int i = info->first_port; i < info->first_port + info->ports; i++) {
        if (nh_ports[i].scl == pin || nh_ports[i].sda == pin) {
            found = i;
            count++;
        }
    }
    return count == 1 ? found : -1;
}

static ear ear_of(int pin) {
    int part = nh_pins[pin].part;
    const nh_part_info *info = &nh_parts[part];
    ear e = {.kind = ELSE, .part = part, .pin = pin - info->first_pin, .core = info->core, .path = info->path};
    e.edge = info->model ? info->model->edge : NULL;
    e.words = e.edge ? nh_talk_words(part, pin) : -1;
    e.self = nh_at.parts + (size_t)part * sizeof(nh_part);
    e.state = nh_at.states[part];
    if (nh_witness) {
        return e; /* the long way sees all */
    }
    if (info->core >= 0) {
        e.kind = e.edge && info->ports == 0 ? CHIP : ELSE;
    } else if (info->model && !e.edge && only_target(info, pin) >= 0) {
        e.kind = WIRE;
        e.port = only_target(info, pin);
        e.wire = nh_at.buses + (size_t)e.port * sizeof(nh_bus);
        e.clock = nh_ports[e.port].scl == pin;
    }
    return e;
}

static void number_ears(void) {
    ears = need(calloc((size_t)nh_board.pins + 1, sizeof *ears));
    for (int pin = 0; pin < nh_board.pins; pin++) {
        ears[pin] = ear_of(pin);
    }
}

void nh_lay_out(void) {
    size_t end = 0;
    number_alarms();
    take(&end, 1, sizeof(nh_device));
    nh_at.parts = take(&end, (size_t)nh_board.parts, sizeof(nh_part));
    nh_at.cores = take(&end, (size_t)nh_board.cores, sizeof(nh_core));
    nh_at.turns = take(&end, (size_t)nh_board.cores, sizeof(nh_time));
    nh_at.soonest = take(&end, (size_t)nh_board.cores / SIDE_BY_SIDE + 1, sizeof(nh_time));
    nh_at.tellings = take(&end, (size_t)nh_board.parts, sizeof(nh_telling));
    nh_at.begins = take(&end, (size_t)nh_board.parts, sizeof(nh_time));
    nh_at.debugs = take(&end, NH_DEBUG_PINS, sizeof(nh_debug));
    nh_at.levels = take(&end, (size_t)nh_board.pins, sizeof(nh_time));
    nh_at.knobs = take(&end, (size_t)nh_board.knobs, sizeof(nh_knob));
    nh_at.buses = take(&end, (size_t)nh_board.ports, sizeof(nh_bus));
    nh_at.alarms = take(&end, (size_t)nh_at.alarm_count, sizeof(nh_time));
    nh_at.values = take(&end, (size_t)nh_board.values, sizeof(double));
    nh_at.outs = take(&end, (size_t)nh_board.pins, 1);
    nh_at.talkers = take(&end, (size_t)nh_board.talkers, sizeof(nh_talker));
    nh_at.stirs = take(&end, (size_t)nh_board.talkers / 64 + 1, sizeof(uint64_t));
    nh_at.told = take(&end, (size_t)nh_board.pins, sizeof(int32_t));
    nh_at.eyed = take(&end, (size_t)nh_board.nets / 64 + 1, sizeof(uint64_t));
    nh_at.ways = take(&end, (size_t)nh_board.talkers * (size_t)nh_board.talkers, sizeof(nh_way));
    nh_at.chatty = take(&end, (size_t)nh_board.nodes, 1);
    nh_at.touches = take(&end, (size_t)nh_board.nets, sizeof(nh_touch));
    nh_at.trains = take(&end, NH_TRAINS, sizeof(nh_train));
    nh_at.shafts = take(&end, (size_t)nh_board.nets, sizeof(nh_shaft));
    nh_at.turners = take(&end, (size_t)nh_board.pins, sizeof(nh_turner));
    nh_at.bodies = take(&end, 1, nh_moves ? nh_moves->size() : 0);
    nh_at.circuit = take(&end, 1, nh_circuit_size());
    nh_at.states = need(calloc((size_t)nh_board.parts + 1, sizeof(size_t)));
    for (int part = 0; part < nh_board.parts; part++) {
        const nh_model *m = nh_parts[part].model;
        if (m && (m->keeps > m->state_size || (m->keeps && nh_parts[part].core >= 0))) {
            nh_die("`%s`: it cannot keep the first %zu bytes of its state", nh_parts[part].path, m->keeps);
        }
        nh_at.states[part] = take(&end, 1, m ? m->state_size : 0);
    }
    nh_at.cpus = need(calloc((size_t)nh_board.cores + 1, sizeof(size_t)));
    for (int core = 0; core < nh_board.cores; core++) {
        nh_at.cpus[core] = nh_at.states[nh_chips[core]];
    }
    places = need(calloc((size_t)nh_board.cores + 1, sizeof *places));
    aside_until = need(calloc((size_t)nh_board.cores + 1, sizeof *aside_until));
    wanted = need(calloc((size_t)nh_board.cores + 1, sizeof *wanted));
    nh_at.pages = need(calloc((size_t)nh_board.cores + 1, sizeof(size_t)));
    for (int core = 0; core < nh_board.cores; core++) {
        const nh_firmware *f = nh_programs[core].firmware;
        nh_at.pages[core] = take(&end, f ? f->pages : 0, sizeof(nh_page));
    }
    nh_at.size = take(&end, 0, 0);
}

void nh_make_devices(int nodes) {
    nh_nodes = nodes;
    blocks = need(aligned_alloc(64, nh_at.size * (size_t)nodes));
    memset(blocks, 0, nh_at.size * (size_t)nodes);
    nh_make_tapes(nodes);
    number_ears();
    nh_talk_number();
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
    nh_others_next(d);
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

static __attribute__((noinline)) void find_error(nh_device *d, const nh_circuit *c) {
    const char *error = nh_circuit_error(c);
    if (error && !*trouble) {
        unsolved = true;
        nh_give_up(d, "%s", error);
    }
}

static inline nh_time ask_circuit(nh_device *d, nh_circuit *c) {
    nh_time next = d->due[NH_CIRCUIT] = nh_circuit_next(c);
    d->stale = false;
    /* A circuit that cannot go on has nothing to come. */
    if (next == NH_NEVER) {
        find_error(d, c);
    }
    return next;
}

static nh_due earliest(nh_device *d) {
    nh_due first = 0;
    if (d->stale) {
        nh_enter(-1, at_circuit);
        ask_circuit(d, nh_circuit_at(d));
    }
    for (nh_due i = 1; i < NH_DUES; i++) {
        first = d->due[i] < d->due[first] ? i : first;
    }
    return first;
}

/* ---------------------------------------------------------- models at work */

/* What a part has told its pins is gone with its supply. */
static void forget_part(nh_device *d, int part) {
    const nh_part_info *info = &nh_parts[part];
    for (int i = info->first_pin; i < info->first_pin + info->pins; i++) {
        outs_of(d)[i] &= HELD | RAISED | HUNG;
    }
    for (int i = info->first_port; i < info->first_port + info->ports; i++) {
        memset(nh_bus_at(d, i), 0, sizeof(nh_bus));
        nh_bus_alarm(d, i, NH_NEVER);
    }
    nh_talk_power(d, part);
    nh_shaft_power(d, part);
    if (info->model) {
        set_alarm(d, nh_at.alarm_of[part], NH_NEVER);
    }
}

static size_t size_of(const nh_frame *f) {
    return (size_t)f->width * f->height * (f->rgb ? 3 : 1);
}

static void look(nh_device *d, int part, nh_frame *out) {
    const nh_model *m = nh_parts[part].model;
    nh_enter(part, "frame()");
    looking = true;
    m->frame(nh_part_at(d, part), nh_state_at(d, part), out);
    looking = false;
    if (size_of(out) > NH_FRAME_BYTES) {
        nh_die("`%s`: a picture of %d x %d pixels is too large", nh_parts[part].path, out->width, out->height);
    }
}

bool nh_picture(nh_device *d, int part, nh_frame *out) {
    static uint8_t pixels[NH_FRAME_BYTES];
    const nh_part *p = nh_part_at(d, part);
    *out = (nh_frame){p->width, p->height, p->rgb, pixels};
    size_t black = size_of(out);
    memset(pixels, 0, black);
    if (p->on) {
        look(d, part, out);
    }
    /* Nobody has looked before, or it has grown since power-up. */
    if (size_of(out) > black) {
        memset(pixels, 0, sizeof pixels);
        look(d, part, out);
    }
    return out->width > 0 && out->height > 0;
}

static uint32_t pixel(const nh_frame *f, int i) {
    const uint8_t *p = f->pixels + i * (f->rgb ? 3 : 1);
    return f->rgb ? (uint32_t)(p[0] << 16 | p[1] << 8 | p[2]) : p[0] * 0x010101u;
}

int nh_lit(const nh_frame *f) {
    int lit = 0, count = f->width * f->height;
    const uint8_t *grey = f->pixels;
    for (int i = 0; !f->rgb && i < count; i++) {
        lit += grey[i] != 0;
    }
    for (int i = 0; f->rgb && i < count; i++) {
        lit += pixel(f, i) != 0;
    }
    return lit;
}

static int brightest(const uint8_t *bytes, int count) {
    int most = 0;
    for (int i = 0; i < count; i++) {
        most = bytes[i] > most ? bytes[i] : most;
    }
    return most;
}

int nh_differ(const nh_frame *f, const uint8_t *wanted, nh_box *box) {
    int differ = 0, channels = f->rgb ? 3 : 1, count = f->width * f->height;
    /* A dark display stays dark, however bright the picture is. */
    int most = brightest(f->pixels, channels * count), full = brightest(wanted, 3 * count);
    *box = (nh_box){f->width, f->height, 0, 0};
    for (int i = 0; i < count; i++) {
        const uint8_t *is = f->pixels + channels * i, *w = wanted + 3 * i;
        bool same = f->rgb || (2 * is[0] > most) == (2 * brightest(w, 3) > full);
        for (int j = 0; f->rgb && j < 3; j++) {
            same = same && abs((most ? is[j] * full / most : 0) - w[j]) * 10 <= 255;
        }
        if (!same) {
            int x = i % f->width, y = i / f->width;
            differ++;
            box->left = x < box->left ? x : box->left;
            box->top = y < box->top ? y : box->top;
            box->right = x >= box->right ? x + 1 : box->right;
            box->bottom = y + 1;
        }
    }
    return differ;
}

nh_colors nh_both(nh_colors a, nh_colors b) {
    nh_colors out = {0, 0};
    for (uint32_t part = 0xff0000; part; part >>= 8) {
        out.least |= (a.least & part) < (b.least & part) ? a.least & part : b.least & part;
        out.most |= (a.most & part) > (b.most & part) ? a.most & part : b.most & part;
    }
    return out;
}

nh_colors nh_colors_of(const nh_frame *f) {
    nh_colors all = {pixel(f, 0), pixel(f, 0)};
    for (int i = 1; i < f->width * f->height; i++) {
        all = nh_both(all, (nh_colors){pixel(f, i), pixel(f, i)});
    }
    return all;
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
        memset((uint8_t *)state + m->keeps, 0, m->state_size - m->keeps);
    }
    if (nh_parts[part].core >= 0) {
        nh_chip_begins(d, part);
        nh_core_power(d, nh_parts[part].core);
    }
    if (m->power) {
        nh_enter(part, "power()");
        m->power(p, state, on);
        nh_core_settle(d, part);
    }
    if (on) {
        nh_talk_ready(d, part);
    }
    for (int i = 0; on && i < nh_parts[part].knobs; i++) {
        int knob = nh_parts[part].first_knob + i;
        if (nh_knob_at(d, knob)->unheard) {
            nh_knob_at(d, knob)->unheard = false;
            nh_enter(part, "stimulus()");
            m->stimulus(p, state, i, nh_knob_now(d, knob));
            nh_core_settle(d, part);
        }
    }
    if (on && m->frame) {
        measure_picture(d, part);
    }
}

static bool sent_back; /* the chip wants the edge when the core is there */

bool nh_core_is_here(int core) {
    sent_back = places[core] != HERE;
    return !sent_back;
}

/* What becomes of an event. */
typedef enum {
    HANDLED,
    CHIPS, /* the same, by a chip, which may have changed its registers */
    WAITS, /* for its core */
} outcome;

static inline nh_part *part_of(nh_device *d, const ear *who) {
    return (nh_part *)((uint8_t *)d + who->self);
}

/* Calls edge(). False if the chip wants it again when the core is there. */
static inline bool told(nh_device *d, const ear *who, bool high) {
    if (who->words >= 0 && nh_talk_twice(d, who->words)) {
        return true;
    }
    nh_is_at(who->path, "edge()");
    who->edge(part_of(d, who), (uint8_t *)d + who->state, who->pin, high);
    nh_is_at(NULL, at_circuit);
    bool done = !sent_back;
    sent_back = false;
    return done;
}

static outcome hears(nh_device *d, const ear *who, bool high) {
    if (!told(d, who, high)) {
        return WAITS;
    }
    nh_core_settle(d, who->part);
    return who->core >= 0 && places[who->core] == HERE ? CHIPS : HANDLED;
}

static outcome edge(nh_device *d, int pin, bool high) {
    const ear *who = &ears[pin];
    const nh_part_info *info = &nh_parts[who->part];
    if (!info->model || !part_of(d, who)->on) {
        return HANDLED;
    }
    nh_saw_it(d, NH_CIRCUIT, NH_SAW_EDGE, who->part, who->pin * 2 + high);
    outcome what = who->edge ? hears(d, who, high) : HANDLED;
    for (int i = info->first_port; what != WAITS && i < info->first_port + info->ports; i++) {
        nh_bus_edge(d, i, pin, high);
    }
    if (what != WAITS && info->talkers) {
        nh_talk_edge(d, who->part, pin, high);
    }
    return what;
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

/* A part without a supply is not on yet at time 0. */
void nh_turn(nh_device *d, int knob, double value) {
    int part = nh_knobs[knob].part, index = knob - nh_parts[part].first_knob;
    const nh_model *m = nh_parts[part].model;
    nh_saw_it(d, NH_STORY, NH_SAW_TURN, part, index);
    if (m && m->stimulus && nh_part_at(d, part)->on) {
        nh_enter(part, "stimulus()");
        m->stimulus(nh_part_at(d, part), nh_state_at(d, part), index, value);
        nh_core_settle(d, part);
    } else if (m && m->stimulus && !nh_parts[part].supplied) {
        nh_knob_at(d, knob)->unheard = true;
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
        nh_write_line(d, d->now, part, false, lost, sizeof lost - 1);
    }
}

void nh_radio_comes(nh_device *d, int part, const uint8_t *bytes, size_t length) {
    const nh_model *m = nh_parts[part].model;
    if (!m || !m->radio || !nh_part_at(d, part)->on) {
        return;
    }
    nh_saw_it(d, NH_STORY, NH_SAW_RADIO, part, (int)length);
    nh_enter(part, "radio()");
    m->radio(nh_part_at(d, part), nh_state_at(d, part), bytes, length);
    nh_core_settle(d, part);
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

static void let_go_of_all(nh_device *d, int part) {
    const nh_part_info *info = &nh_parts[part];
    for (int pin = info->first_pin; pin < info->first_pin + info->pins; pin++) {
        let_go(d, pin);
    }
}

/* With a supply that has been there for long: the inputs that are high are told. */
static void begin_anew(nh_device *d, int part) {
    const nh_part_info *info = &nh_parts[part];
    power(d, part, true);
    for (int pin = info->first_pin; pin < info->first_pin + info->pins; pin++) {
        if (nh_pins[pin].input && nh_circuit_level(nh_circuit_at(d), pin)) {
            edge(d, pin, true);
        }
    }
}

static void hold_one(nh_device *d, int core, bool hold) {
    int part = nh_chips[core];
    if (nh_core_at(d, core)->held == hold) {
        return;
    }
    nh_core_at(d, core)->held = hold;
    if (!nh_part_at(d, part)->on) {
        return;
    }
    let_go_of_all(d, part);
    power(d, part, false);
    begin_anew(d, part);
}

/* As if the supply had gone and come back, for the chips alone. */
void nh_hold(nh_device *d, bool hold) {
    for (int core = 0; core < nh_board.cores; core++) {
        hold_one(d, core, hold);
    }
}

/* ------------------------------------------------------------- what breaks */

static void stand_still(nh_device *d, int part) {
    const nh_part_info *info = &nh_parts[part];
    for (int pin = info->first_pin; pin < info->first_pin + info->pins; pin++) {
        nh_out now;
        if (nh_talk_level(d, pin, &now)) {
            nh_train_ends(d, pin);
            nh_put(d, pin, now);
        }
    }
    nh_talk_power(d, part);
    for (int i = info->first_port; i < info->first_port + info->ports; i++) {
        nh_bus_alarm(d, i, NH_NEVER);
    }
    set_alarm(d, nh_at.alarm_of[part], NH_NEVER);
    nh_core_power(d, info->core);
    nh_part_at(d, part)->on = false;
}

static void mend(nh_device *d, int part) {
    nh_part *p = nh_part_at(d, part);
    int core = nh_parts[part].core;
    if (core >= 0) {
        nh_core_goes_on(d, core);
    }
    if (p->ails == NH_SOUND) {
        return;
    }
    if (p->ails == NH_STANDS_STILL) {
        let_go_of_all(d, part);
        power(d, part, false);
    }
    p->ails = NH_SOUND;
    if (p->fed) {
        begin_anew(d, part);
    }
}

bool nh_break(nh_device *d, int part, nh_ailment how, const char **why) {
    nh_part *p = nh_part_at(d, part);
    int core = nh_parts[part].core;
    if (!nh_parts[part].model) {
        *why = "it has no model, so there is nothing that could stop";
        return false;
    }
    if (core < 0 && (how == NH_HANGS || how == NH_STANDS_STILL)) {
        *why = "it is no microcontroller";
        return false;
    }
    if (!p->fed && (how == NH_HANGS || how == NH_STANDS_STILL)) {
        *why = "it has no supply at this moment";
        return false;
    }
    if (p->ails == how && how != NH_SOUND) {
        return true;
    }
    mend(d, part);
    if (how == NH_HANGS) {
        nh_core_at(d, core)->hung = true;
        nh_core_turn(d, core);
    } else if (how == NH_STANDS_STILL) {
        stand_still(d, part);
        p->ails = NH_STANDS_STILL;
    } else if (how == NH_IS_OFF) {
        if (p->on) {
            let_go_of_all(d, part);
            power(d, part, false);
        }
        p->ails = NH_IS_OFF;
    }
    return true;
}

/* The circuit says that a supply has come or gone. */
static void feed(nh_device *d, int part, bool on) {
    nh_part *p = nh_part_at(d, part);
    p->fed = on;
    if (p->ails == NH_IS_OFF) {
        return;
    }
    p->ails = NH_SOUND;
    power(d, part, on);
}

/* ---------------------------------------------------------------- the loop */

/* What is handled while translated code is under way concerns other parts. An event of the
 * circuit for a chip waits here until its core has come to it and has left its registers in
 * order. A chip may take an edge without that, see nh_core_lags(), unless the core looks at
 * registers on its way: an edge changes what it sees. */
static struct {
    bool waits;
    nh_event event;
} aside;
static nh_time limit; /* of the run under way: before this a core has to stop, */
static nh_time last;  /* and up to this everything else may happen */

/* Whether a chip can be told of an event now. Nobody looks on when an edge may come again. */
static bool chip_hears(nh_device *d, int core, const nh_event *e) {
    place is = places[core];
    return is == HERE ||
           (e->kind == NH_EV_EDGE && (is == BEHIND || is == ASIDE_BEHIND) && !nh_witness && nh_cpu_at(d, core)->lags);
}

static int core_of(const nh_event *e) {
    return nh_parts[e->kind == NH_EV_EDGE ? ears[e->index].part : e->index].core;
}

static __attribute__((noinline)) outcome whatever(nh_device *d, const nh_event *e) {
    int part = e->kind == NH_EV_EDGE ? ears[e->index].part : e->index;
    int core = core_of(e);
    if (core >= 0 && !chip_hears(d, core, e)) {
        return WAITS;
    }
    outcome what = core >= 0 ? CHIPS : HANDLED;
    if (e->kind == NH_EV_EDGE) {
        what = edge(d, e->index, e->high);
    } else if (e->kind == NH_EV_MOVED) {
        if (nh_part_at(d, part)->on) {
            set_alarm(d, nh_at.alarm_of[part], nh_time_of(d));
        }
    } else {
        feed(d, part, e->high);
    }
    nh_enter(-1, at_circuit);
    return what;
}

/* Most edges are those of a bus: at its targets, which mostly note them, and at the chip while its
 * core is behind. Both have a way of their own. */
HOT outcome happens(nh_device *d, const nh_event *e) {
    if (e->kind != NH_EV_EDGE) {
        return whatever(d, e);
    }
    const ear *who = &ears[e->index];
    if (who->kind == ELSE || !part_of(d, who)->on) {
        return whatever(d, e);
    }
    if (who->kind == WIRE) {
        nh_bus *b = (nh_bus *)((uint8_t *)d + who->wire);
        if (!nh_bus_notes(b, who->clock, e->high)) {
            nh_bus_hears(d, b, who->port, who->clock, e->high);
            nh_enter(-1, at_circuit);
        }
        return HANDLED;
    }
    nh_cpu *c = (nh_cpu *)((uint8_t *)d + who->state);
    if ((places[who->core] != BEHIND && places[who->core] != ASIDE_BEHIND) || !c->lags) {
        return whatever(d, e);
    }
    c->steady = 0;
    return told(d, who, e->high) ? HANDLED : WAITS;
}

/* What the circuit has to tell about the present moment. The outcome that weighs most. */
HOT outcome listen(nh_device *d, nh_circuit *circuit) {
    nh_event e;
    outcome most = HANDLED;
    while (nh_circuit_event(circuit, &e)) {
        outcome what = happens(d, &e);
        most = what > most ? what : most;
        if (what == WAITS) {
            aside.waits = true;
            aside.event = e;
            break;
        }
    }
    return most;
}

/* The same after something has waited for the core, which may go on waiting. */
static void fetch_for(nh_device *d, const nh_event *e);
static __attribute__((noinline)) void listen_again(nh_device *d) {
    fetch_for(d, &aside.event);
    if (aside.waits && whatever(d, &aside.event) != WAITS) {
        aside.waits = false;
        listen(d, nh_circuit_at(d));
    }
}

/* What an event takes besides the work of the circuit, in the unit of nh_circuit_work(). */
#define EVENT_WORK 4
/* So much of that a usual processor does in a second. */
#define A_SECOND 8e7
/* After so many events it is time to look whether they were too many. */
#define LOOK 256

nh_work nh_done = {.at_once = INFINITY};

uint64_t nh_worked(void) {
    uint64_t all = nh_done.events * EVENT_WORK;
    for (int i = 0; i < nh_nodes; i++) {
        all += nh_circuit_work(nh_circuit_at(nh_device_at(i)));
    }
    return all - nh_done.before;
}

void nh_count_anew(void) {
    nh_done.events = nh_done.before = 0;
    nh_done.before = nh_worked();
    nh_done.since = nh_device_at(0)->now;
}

static __attribute__((noinline)) bool too_much(nh_time t) {
    return (double)nh_worked() > nh_done.at_once + nh_done.per_second * (double)(t - nh_done.since) / NH_S;
}

/* Whoever has so much to do in so little time does not get on: a model that wants
 * to be woken at once each time it is woken, or a picosecond later. Or it does get on,
 * but nobody wants to wait for it: a supply that swings around the level at which a chip
 * starts. What a scenario holds comes to an end by itself. */
static inline bool crowded(nh_device *d, nh_time t) {
    if (t - d->counting > 10 * NH_US) {
        d->counting = t;
        d->events = 0;
    }
    d->events++;
    nh_done.events++;
    return d->events > 1000000 || (nh_done.events % LOOK == 0 && too_much(t));
}

static void give_up(nh_device *d, nh_due due) {
    char many[120];
    if (d->events > 1000000) {
        snprintf(many, sizeof many, "a million events within 10 us, the last at %.12g s", (double)d->now / NH_S);
    } else {
        snprintf(many, sizeof many, "this takes too long: %.2g s of the device took about %.2g s of a processor",
                 (double)(d->now - nh_done.since) / NH_S, (double)nh_worked() / A_SECOND);
    }
    if (due == NH_CIRCUIT) {
        nh_give_up(d, "%s, and the circuit has more to come", many);
        return;
    }
    if (due == NH_TALK) {
        nh_give_up(d, "%s, and there are more messages to come", many);
        return;
    }
    const char *path = nh_parts[alarm_infos[next_alarm(d)].part].path;
    nh_give_up(d, "%s, and `%s` wants to be woken again", many, path);
}

/* Time goes on to t, when this is due. False if it is one thing too many. */
static inline bool goes_on(nh_device *d, nh_due due, nh_time t) {
    if (t < d->now) {
        nh_die("%s asks for a moment that is over", due == NH_CIRCUIT ? "the circuit" : "the runtime");
    }
    if ((due == NH_CIRCUIT || due == NH_WAKE || due == NH_TALK) && crowded(d, t)) {
        give_up(d, due);
        return false;
    }
    d->now = d->acted = t;
    return true;
}

HOT outcome circuit_due(nh_device *d, nh_circuit *circuit) {
    d->stale = true;
    nh_circuit_advance(circuit, d->now);
    return listen(d, circuit);
}

/* One thing that is due. False if it is one too many. */
static bool handled(nh_device *d, nh_due due) {
    void (*const others[NH_DUES])(nh_device *) = {
        [NH_CLOSE] = nh_check_close, [NH_STORY] = nh_story_due, [NH_SPIN] = nh_shaft_due,
        [NH_TALK] = nh_talk_due,     [NH_WAKE] = wake,          [NH_BODIES] = nh_moves ? nh_moves->due : NULL,
        [NH_OPEN] = nh_check_open};
    if (!goes_on(d, due, d->due[due])) {
        return false;
    }
    if (due == NH_CIRCUIT) {
        nh_enter(-1, at_circuit);
        circuit_due(d, nh_circuit_at(d));
    } else {
        others[due](d);
    }
    return true;
}

/* Handles events of the circuit one after the other as long as they come before everything
 * else and up to `end`, and until a chip has something to do or the run cannot go on.
 * They are most of what happens. Returns when something is due next, the present moment if
 * that is not certain. */
HOT nh_time follow_circuit(nh_device *d, nh_time end) {
    nh_circuit *circuit = nh_circuit_at(d);
    nh_enter(-1, at_circuit);
    nh_time next = d->stale ? ask_circuit(d, circuit) : d->due[NH_CIRCUIT];
    while (next <= end && next < d->others) {
        if (!goes_on(d, NH_CIRCUIT, next)) {
            return next;
        }
        if (circuit_due(d, circuit) != HANDLED) {
            return next;
        }
        nh_here.count++;
        nh_breathe();
        next = ask_circuit(d, circuit);
    }
    return next < d->others ? next : d->others;
}

/* Whether nobody is concerned whose core is on its way. */
static bool of_others(const nh_device *d, nh_due due) {
    if (due != NH_WAKE) {
        return due == NH_CIRCUIT;
    }
    int core = nh_parts[alarm_infos[next_alarm(d)].part].core;
    return core < 0 || places[core] == HERE;
}

/* When each core goes on, NH_NEVER for one that has nothing to do or is on its way. */
static inline nh_time *turns_of(const nh_device *d) {
    return (nh_time *)((uint8_t *)(uintptr_t)d + nh_at.turns);
}
static inline nh_time *soonest_of(const nh_device *d) {
    return (nh_time *)((uint8_t *)(uintptr_t)d + nh_at.soonest);
}

void nh_core_turn(nh_device *d, int core) {
    const nh_core *k = nh_core_at(d, core);
    nh_time *turns = turns_of(d), *soonest = &soonest_of(d)[core / SIDE_BY_SIDE];
    turns[core] = !k->awake || k->hung   ? NH_NEVER
                  : places[core] == HERE ? k->reach
                  : is_aside(core)       ? aside_until[core]
                                         : NH_NEVER;
    *soonest = NH_NEVER;
    for (int i = core - core % SIDE_BY_SIDE, n = 0; i < nh_board.cores && n < SIDE_BY_SIDE; i++, n++) {
        *soonest = turns[i] < *soonest ? turns[i] : *soonest;
    }
}

/* The core that goes on next, or -1. One on its way is not asked. */
static inline int next_core(const nh_device *d) {
    const nh_time *turns = turns_of(d), *soonest = soonest_of(d);
    nh_time least = NH_NEVER;
    int core = -1;
    for (int i = 0; i * SIDE_BY_SIDE < nh_board.cores; i++) {
        if (soonest[i] < least) {
            least = soonest[i];
            core = i * SIDE_BY_SIDE;
        }
    }
    while (core >= 0 && turns[core] != least) {
        core++;
    }
    return core;
}
static inline nh_time reach_of(const nh_device *d, int core) {
    return core < 0 ? NH_NEVER : turns_of(d)[core];
}

/* The moment before which `core` has its turn if another one goes on at t. */
static inline nh_time turn_until(int core, int other, nh_time t) {
    return t < NH_NEVER ? t + (core < other) : t;
}

/* When one that is let go now has to stop for the next of the others. */
static nh_time others_turn(nh_device *d, int core) {
    place was = places[core];
    places[core] = BEHIND;
    nh_core_turn(d, core);
    int other = next_core(d);
    places[core] = was;
    nh_core_turn(d, core);
    return turn_until(core, other, reach_of(d, other));
}

bool nh_core_lets_by(nh_device *d, int core) {
    return is_aside(core) || d->due[earliest(d)] <= reach_of(d, core) || next_core(d) != core;
}

static inline nh_time sooner(nh_time a, nh_time b) {
    return a < b ? a : b;
}

/* A core that was set aside has its turn. */
static void in_order(nh_device *d, int core) {
    if (is_aside(core)) {
        places[core] = HERE;
        nh_core_turn(d, core);
    }
}

/* Something at t concerns this core. If it was set aside it is in order again, and has its turn before that. Returns
 * whether it has to go on until then. */
static bool fetch(nh_device *d, int core, nh_time t) {
    if (core < 0 || !is_aside(core)) {
        return false;
    }
    places[core] = HERE;
    wanted[core] = t;
    nh_core_turn(d, core);
    return reach_of(d, core) < t;
}
static bool fetch_all(nh_device *d, nh_time t) {
    bool any = false;
    for (int core = 0; core < nh_board.cores; core++) {
        any |= fetch(d, core, t);
    }
    return any;
}
static bool fetch_whom(nh_device *d, nh_due due, nh_time t) {
    return due == NH_CIRCUIT ? false
           : due == NH_WAKE  ? fetch(d, nh_parts[alarm_infos[next_alarm(d)].part].core, t)
                             : fetch_all(d, t);
}

/* Brings the core that this event is for up to the present moment. */
static void fetch_for(nh_device *d, const nh_event *e) {
    int core = core_of(e);
    if (!fetch(d, core, d->now)) {
        return;
    }
    nh_time outer = limit, before = last;
    limit = sooner(outer, d->now);
    last = sooner(before, d->now);
    nh_core_run(d, core, d->now);
    limit = outer;
    last = before;
}

/* An event waits for a core that is on its way. For one that is set aside it does not have to. */
static bool has_to_wait(nh_device *d) {
    while (aside.waits && !*trouble && core_of(&aside.event) >= 0 && is_aside(core_of(&aside.event))) {
        listen_again(d);
    }
    return aside.waits;
}

/* Lets a core go up to `stop` while that of `waiting` has nothing to do before `end`. */
static void between(nh_device *d, int core, int waiting, nh_time end, nh_time stop) {
    nh_time outer = limit, before = last;
    limit = sooner(outer, turn_until(core, waiting, end));
    /* That may be a picosecond later, for its turn at this very moment, but the other one has its
     * own then, and time does not go back. */
    last = sooner(before, end);
    in_order(d, core);
    nh_core_run(d, core, sooner(sooner(stop, others_turn(d, core)), limit));
    limit = outer;
    last = before;
    if (aside.waits) {
        listen_again(d);
    }
}

/* Handles what is due up to `end` and none of the business of `waiting`, whose core is on its
 * way, turns of other cores included. Returns when that comes. */
static nh_time meanwhile(nh_device *d, nh_time end, int waiting) {
    for (;;) {
        nh_time next = follow_circuit(d, sooner(end, reach_of(d, next_core(d))));
        if (aside.waits && !has_to_wait(d)) {
            continue;
        }
        int core = next_core(d);
        nh_time reach = reach_of(d, core);
        if (aside.waits || *trouble || (next > end && reach == NH_NEVER)) {
            return next;
        }
        nh_due due = earliest(d);
        next = d->due[due];
        if (reach < next && reach < sooner(limit, turn_until(core, waiting, end))) {
            between(d, core, waiting, end, next);
            if (has_to_wait(d) || *trouble) {
                return d->now;
            }
            continue;
        }
        if (next > end) {
            return sooner(next, turn_until(waiting, core, reach));
        }
        if (due == NH_WAKE && fetch_whom(d, due, next)) {
            continue;
        }
        if (!of_others(d, due) || !handled(d, due) || has_to_wait(d)) {
            return next;
        }
    }
}

/* See interp.h. The registers of the core are not in order, so its chip can hear of nothing. */
void nh_core_more(nh_part *p, uint64_t quiet, bool looks, bool rounds) {
    nh_device *d = device_of(p);
    int core = d->core;
    nh_cpu *c = nh_cpu_at(d, core);
    const nh_place here = nh_here;
    int64_t cycle = nh_cycle_of(c);
    if (is_aside(core)) {
        nh_core_stop(d, 0);
        return;
    }
    nh_time begins = nh_time_at(c, cycle);
    if (rounds && quiet && layers >= LAYERS && !aside.waits && !*trouble && begins >= wanted[core]) {
        places[core] = looks ? ASIDE_LOOKING : ASIDE_BEHIND;
        aside_until[core] = nh_time_at(c, cycle + (int64_t)quiet);
        nh_core_stop(d, 0);
        return;
    }
    nh_core_stock(d, core);
    d->running = false;
    nh_time stop = d->now;
    if (!aside.waits || nh_time_at(c, cycle) >= stop) {
        nh_time reach = nh_time_at(c, cycle + (int64_t)quiet);
        places[core] = looks ? LOOKING : BEHIND;
        layers++;
        nh_core_turn(d, core);
        if (aside.waits) {
            listen_again(d);
        }
        stop = aside.waits ? stop : meanwhile(d, sooner(reach, last), core);
        places[core] = HERE;
        layers--;
        nh_core_turn(d, core);
    }
    /* A core that let the others go on for a while and is stopped for a trouble asks once more, from where it was and
     * for no time at all. */
    if (!aside.waits && !*trouble && d->now > nh_time_at(c, cycle + (int64_t)quiet)) {
        nh_die("the runtime went past the moment at which `%s` goes on", nh_parts[nh_chips[core]].path);
    }
    d->running = true;
    d->core = core;
    nh_core_stop(d, *trouble ? 0 : sooner(stop, limit));
    nh_here.path = here.path;
    nh_here.what = here.what;
}

static void run_device(nh_device *d, nh_time until) {
    limit = last = until;
    for (;; nh_breathe()) {
        if (aside.waits) {
            listen_again(d);
        }
        follow_circuit(d, sooner(until, reach_of(d, next_core(d))));
        if (*trouble) {
            return;
        }
        nh_due due = earliest(d);
        nh_time t = d->due[due], stop = sooner(t, until);
        if (*trouble) {
            return;
        }
        int core = next_core(d);
        if (reach_of(d, core) < stop) {
            in_order(d, core);
            nh_core_run(d, core, sooner(stop, others_turn(d, core)));
            continue;
        }
        if (t > until ? fetch_all(d, until) : fetch_whom(d, due, t)) {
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
        nh_time reach = reach_of(d, next_core(d));
        t = reach < t ? reach : t;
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
    d->others = d->next_look = d->end = NH_NEVER;
    for (int core = 0; core < nh_board.cores; core++) {
        nh_core_at(d, core)->sp_min = UINT32_MAX;
        nh_core_turn(d, core);
    }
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
    nh_talk_start(d);
    nh_shaft_start(d);
    if (nh_moves) {
        nh_moves->start(d);
    }
    nh_enter(-1, "the circuit");
    d->exact = s->fidelity != NH_FAST;
    d->pulses = s->fidelity == NH_EXACT;
    nh_circuit_start(nh_circuit_at(d), s->fidelity, params, s->ambient);
    d->stale = true;
    free(params);
}

/* ---------------------------------------------------------------- services */

nh_device *nh_acting(const nh_part *p, const char *service) {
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
    nh_device *d = nh_acting(p, "nh_wake_at");
    nh_time now = nh_time_of(d);
    if (p->on) {
        set_alarm(d, nh_at.alarm_of[p->index], t < now ? now : t);
    }
}

/* Whether firmware had a say in what a chip tells its pins: before its first instruction the chip itself, or the
 * program in its ROM, has set them. */
static bool has_run(nh_device *d, int pin) {
    for (int core = 0; core < nh_board.cores; core++) {
        const nh_part_info *info = &nh_parts[nh_chips[core]];
        if (pin >= info->first_pin && pin < info->first_pin + info->pins) {
            return nh_core_at(d, core)->instructions > 0 || (d->running && d->core == core);
        }
    }
    return true;
}

/* Remembers what a pin was told, and that it has held its net; false when it is told the same again. */
static bool tell(nh_device *d, int pin, int mask, int bits) {
    uint8_t *told = &outs_of(d)[pin], was = *told;
    *told = (uint8_t)((was & ~mask) | bits | ((bits & (OUT | PULL)) != 0 ? HELD : 0));
    bool news = ((*told ^ was) & mask) != 0;
    if (news && mask == OUT && bits == NH_HIGH && !(was & RAISED) && has_run(d, pin)) {
        *told |= RAISED;
    }
    return news;
}

bool nh_has_held(nh_device *d, int pin) {
    return (outs_of(d)[pin] & HELD) != 0;
}
bool nh_has_raised(nh_device *d, int pin) {
    return (outs_of(d)[pin] & RAISED) != 0;
}
bool nh_has_hung(nh_device *d, int pin) {
    return (outs_of(d)[pin] & HUNG) != 0;
}
void nh_raises(nh_device *d, int pin) {
    outs_of(d)[pin] |= HELD | RAISED;
}

/* 64 MB of readings, and more events than any device has. */
#define READINGS_KEPT ((size_t)4 << 20)
/* A bridge that has not moved for so long does not pulse: the slowest one hears more than 500 a second. */
#define GATES_REST (2 * NH_MS)

void nh_note_event(nh_device *d, nh_time at, nh_mark_kind kind, uint64_t what) {
    const nh_mark now = {.at = at, .what = what, .kind = kind};
    nh_tape *t = nh_tape_at(d, NH_EVENTS);
    if (!d->reads) {
        return;
    }
    if (t->length >= READINGS_KEPT * sizeof now) {
        d->unread++;
        return;
    }
    nh_add(t, &now, sizeof now);
}

static bool gates_rest(const nh_device *d) {
    return !nh_gates_run(d) && nh_time_of(d) - d->gates.last > GATES_REST;
}

static void gates_end(nh_device *d) {
    const nh_gates *g = &d->gates;
    nh_note_event(d, g->first, NH_BRIDGED, g->pulses ? NH_PULSING : g->high);
    if (g->pulses) {
        nh_note_event(d, g->last, NH_BRIDGED, g->high);
    }
}

static void gates_move(nh_device *d, bool pulses) {
    nh_gates *g = &d->gates;
    if (g->busy && gates_rest(d)) {
        gates_end(d);
        g->busy = false;
    }
    if (!g->busy) {
        *g = (nh_gates){.high = g->high, .first = nh_time_of(d), .busy = true};
    }
    g->last = nh_time_of(d);
    g->pulses |= pulses;
}

void nh_gate(nh_device *d, int pin, bool high) {
    uint64_t bit = (uint64_t)1 << (nh_pins[pin].gate - 1);
    if (!(d->gates.high & bit) == !high) {
        return;
    }
    gates_move(d, false);
    nh_gates *g = &d->gates;
    if (high) {
        g->pulses |= (g->risen & bit) != 0;
        g->risen |= bit;
    }
    g->high ^= bit;
}

void nh_gate_train(nh_device *d) {
    gates_move(d, true);
}

void nh_last_gates(nh_device *d) {
    const nh_gates *g = &d->gates;
    if (g->busy && (!g->pulses || gates_rest(d))) {
        gates_end(d);
    } else if (g->busy) {
        nh_note_event(d, g->first, NH_BRIDGED, NH_PULSING);
    }
}

HOT void put(nh_device *d, int pin, nh_out out) {
    if (out == NH_HIGH && nh_pins[pin].open_drain) {
        out = NH_Z;
    }
    if (tell(d, pin, OUT, out)) {
        if (nh_pins[pin].gate) {
            nh_gate(d, pin, out == NH_HIGH);
        }
        nh_circuit_drive(nh_circuit_at(d), nh_time_of(d), pin, out);
        nh_talk_pin(d, pin);
        nh_disturbed(d);
    }
}
void nh_put(nh_device *d, int pin, nh_out out) {
    put(d, pin, out);
}

void nh_drive(nh_part *p, int pin, nh_out out) {
    nh_device *d = nh_acting(p, "nh_drive");
    int n = pin_number(p, "nh_drive", pin);
    if (p->on) {
        nh_train_ends(d, n);
        if (!nh_talk_rests(d, n, out)) {
            put(d, n, out);
        }
    }
}

void nh_pull(nh_part *p, int pin, nh_out pull) {
    nh_device *d = nh_acting(p, "nh_pull");
    int n = pin_number(p, "nh_pull", pin);
    if (p->on && tell(d, n, PULL, pull << 2)) {
        nh_circuit_pull(nh_circuit_at(d), nh_time_of(d), n, pull);
        nh_talk_pin(d, n);
        nh_disturbed(d);
    }
}

void nh_load(nh_part *p, int pin, double amps) {
    nh_device *d = nh_acting(p, "nh_load");
    int n = pin_number(p, "nh_load", pin);
    finite(p, "nh_load", amps);
    if (p->on) {
        tell(d, n, LOADED, LOADED);
        nh_circuit_load(nh_circuit_at(d), nh_time_of(d), n, amps);
        nh_disturbed(d);
    }
}

void nh_tune(nh_part *p, int param, double value) {
    nh_device *d = nh_acting(p, "nh_tune");
    const nh_part_info *info = &nh_parts[p->index];
    int n = numbered(p, "nh_tune", param, info->first_param, info->params);
    finite(p, "nh_tune", value);
    if (p->on) {
        nh_time now = nh_time_of(d);
        nh_circuit_param(nh_circuit_at(d), now, n, value, now, true);
        nh_talk_param(d, n);
        nh_disturbed(d);
    }
}

void nh_lean(nh_part *p, int param, double by) {
    nh_device *d = nh_acting(p, "nh_lean");
    const nh_part_info *info = &nh_parts[p->index];
    int n = numbered(p, "nh_lean", param, info->first_param, info->params);
    finite(p, "nh_lean", by);
    if (p->on) {
        nh_circuit_lean(nh_circuit_at(d), nh_time_of(d), n, by);
        nh_talk_param(d, n);
        nh_disturbed(d);
    }
}

double nh_given(nh_part *p, int param) {
    nh_device *d = nh_acting(p, "nh_given");
    const nh_part_info *info = &nh_parts[p->index];
    int n = numbered(p, "nh_given", param, info->first_param, info->params);
    return nh_circuit_given(nh_circuit_at(d), nh_time_of(d), n);
}

bool nh_level(nh_part *p, int pin) {
    int n = pin_number(p, "nh_level", pin);
    if (!nh_pins[n].input) {
        nh_die("`%s`: nh_level() for pin %d, which has no input", nh_parts[p->index].path, pin);
    }
    return p->on && nh_circuit_level(nh_circuit_at(device_of(p)), n);
}

bool nh_wired(const nh_part *p, int pin) {
    int n = pin_number(p, "nh_wired", pin);
    for (int i = 0; i < nh_board.pins; i++) {
        if (i != n && nh_pins[i].net == nh_pins[n].net) {
            return true;
        }
    }
    return false;
}

double nh_volts(nh_part *p, int pin) {
    nh_device *d = device_of(p);
    int n = pin_number(p, "nh_volts", pin);
    return nh_circuit_read(nh_circuit_at(d), nh_time_of(d), n);
}

double nh_volt_seconds(nh_part *p, int pin) {
    nh_device *d = nh_acting(p, "nh_volt_seconds");
    int n = pin_number(p, "nh_volt_seconds", pin);
    return nh_circuit_volt_seconds(nh_circuit_at(d), nh_time_of(d), n);
}

bool nh_call_when(nh_part *p, int pin, double volts) {
    nh_device *d = nh_acting(p, "nh_call_when");
    int n = pin_number(p, "nh_call_when", pin);
    return p->on && nh_circuit_eye(nh_circuit_at(d), nh_time_of(d), n, volts);
}

uint32_t nh_converted(nh_part *p, int pin, uint32_t code, uint32_t most) {
    nh_device *d = device_of(p);
    code += d->beside > 0 && code < most ? 1 : 0;
    code -= d->beside < 0 && code > 0 ? 1 : 0;
    nh_reading now = {nh_time_of(d), pin_number(p, "nh_converted", pin), code};
    if (!d->reads) {
        return code;
    }
    nh_tape *t = nh_tape_at(d, NH_READINGS);
    if (t->length >= READINGS_KEPT * sizeof now) {
        d->unread++;
        return code;
    }
    nh_add(t, &now, sizeof now);
    return code;
}

bool nh_hangs(nh_part *p, int pin) {
    nh_device *d = nh_acting(p, "nh_hangs");
    int n = pin_number(p, "nh_hangs", pin);
    if (!nh_pins[n].input) {
        nh_die("`%s`: nh_hangs() for pin %d, which has no input", nh_parts[p->index].path, pin);
    }
    if (!p->on || !nh_talk_hangs(d, n)) {
        return false;
    }
    outs_of(d)[n] |= HUNG;
    return true;
}

double nh_stimulus(nh_part *p, int index) {
    const nh_part_info *info = &nh_parts[p->index];
    return nh_knob_now(device_of(p), numbered(p, "nh_stimulus", index, info->first_knob, info->knobs));
}

double nh_param(nh_part *p, int index) {
    const nh_part_info *info = &nh_parts[p->index];
    return nh_values_at(device_of(p))[numbered(p, "nh_param", index, info->first_value, info->values)];
}

double nh_amps(nh_part *p, int element) {
    nh_device *d = device_of(p);
    const nh_part_info *info = &nh_parts[p->index];
    int n = numbered(p, "nh_amps", element, info->first_param, info->params);
    double amps = nh_circuit_amps(nh_circuit_at(d), nh_time_of(d), n);
    if (isnan(amps)) {
        nh_die("`%s`: nh_amps() of a capacitor, or of an element without one current of its own", info->path);
    }
    return amps;
}

double nh_henries(nh_part *p, int element) {
    nh_device *d = device_of(p);
    const nh_part_info *info = &nh_parts[p->index];
    return nh_circuit_henries(nh_circuit_at(d), nh_time_of(d),
                              numbered(p, "nh_henries", element, info->first_param, info->params));
}

bool nh_half_bridge(nh_part *p, int high, int low, const nh_half *how) {
    nh_device *d = device_of(p);
    const nh_part_info *info = &nh_parts[p->index];
    high = numbered(p, "nh_half_bridge", high, info->first_pin, info->pins);
    low = numbered(p, "nh_half_bridge", low, info->first_pin, info->pins);
    return nh_circuit_half(nh_circuit_at(d), nh_time_of(d), high, low, how);
}

void nh_half_bridge_now(nh_part *p, int high, nh_half_now *now) {
    nh_device *d = device_of(p);
    const nh_part_info *info = &nh_parts[p->index];
    high = numbered(p, "nh_half_bridge_now", high, info->first_pin, info->pins);
    if (!nh_circuit_half_now(nh_circuit_at(d), nh_time_of(d), high, now))
        nh_die("`%s`: nh_half_bridge_now() of transistors that are switched by their gates", info->path);
}

double nh_ambient(nh_part *p) {
    nh_device *d = device_of(p);
    return nh_circuit_ambient_now(nh_circuit_at(d), nh_time_of(d));
}

void nh_tell(nh_part *p, nh_quantity what, double value) {
    nh_device *d = nh_acting(p, "nh_tell");
    if (what != NH_TEMPERATURE) {
        nh_die("`%s`: nh_tell() of a quantity %d that there is not", nh_parts[p->index].path, (int)what);
    }
    nh_telling *t = nh_telling_at(d, p->index);
    finite(p, "nh_tell", value);
    t->low = t->told && t->low < value ? t->low : value;
    t->high = t->told && t->high > value ? t->high : value;
    t->now = value;
    t->told = true;
    nh_check_warmth(d, p->index, value);
}

static nh_time *begin_of(nh_device *d, int part) {
    return (nh_time *)((uint8_t *)d + nh_at.begins) + part;
}

void nh_chip_begins(nh_device *d, int part) {
    const nh_part_info *info = &nh_parts[part];
    *begin_of(d, part) = nh_time_of(d);
    for (int i = 0; i < NH_DEBUG_PINS; i++) {
        nh_debug *k = nh_debug_at(d, i);
        if (k->off && k->pin >= info->first_pin && k->pin < info->first_pin + info->pins) {
            k->off = false;
        }
    }
    memset(nh_unseen_at(d, info->first_pin), 0, (size_t)info->pins * sizeof(nh_time));
}

void nh_level_set(nh_part *p, int pin, bool shows) {
    nh_device *d = nh_acting(p, "nh_level_set");
    nh_time *unseen = nh_unseen_at(d, pin_number(p, "nh_level_set", pin));
    if (shows) {
        *unseen = NH_NEVER;
    } else if (!*unseen) {
        *unseen = nh_time_of(d) - *begin_of(d, p->index) + 1;
    }
}

void nh_debugger_off(nh_part *p, int pin, bool off) {
    nh_device *d = nh_acting(p, "nh_debugger_off");
    int n = pin_number(p, "nh_debugger_off", pin), at = -1;
    for (int i = NH_DEBUG_PINS - 1; i >= 0; i--) {
        const nh_debug *k = nh_debug_at(d, i);
        if (k->off && k->pin == n) {
            nh_debug_at(d, i)->off = off;
            return;
        }
        at = k->off ? at : i;
    }
    if (!off) {
        return;
    }
    if (at < 0) {
        nh_die("`%s`: more than %d pins are taken away from debuggers", nh_parts[p->index].path, NH_DEBUG_PINS);
    }
    *nh_debug_at(d, at) = (nh_debug){n, true, nh_time_of(d) - *begin_of(d, p->index)};
}

void nh_wears(nh_part *p, uint32_t at, uint32_t bytes, double cycles) {
    nh_device *d = nh_acting(p, "nh_wears");
    nh_tape *worn = nh_tape_at(d, NH_WORN);
    size_t count = worn->length / sizeof(nh_wear), i = 0;
    const nh_wear *all = (const nh_wear *)worn->bytes;
    while (i < count && !(all[i].part == p->index && all[i].at == at && all[i].bytes == bytes)) {
        i++;
    }
    if (i == count) {
        nh_wear first = {.part = p->index, .at = at, .bytes = bytes};
        nh_add(worn, &first, sizeof first);
    }
    nh_wear *place = (nh_wear *)worn->bytes + i;
    place->times++;
    place->cycles = finite(p, "nh_wears", cycles);
    memmove(place->last, place->last + 1, sizeof place->last - sizeof place->last[0]);
    place->last[NH_WEAR_TIMES - 1] = nh_time_of(d);
}

void nh_reset_tellings(nh_device *d) {
    for (int part = 0; part < nh_board.parts; part++) {
        nh_telling *t = nh_telling_at(d, part);
        t->low = t->high = t->now;
    }
}

int nh_node(const nh_part *p) {
    return device_of((nh_part *)(uintptr_t)p)->node;
}

uint64_t nh_which(const nh_part *p) {
    uint64_t x = 0xcbf29ce484222325u; /* FNV-1a */
    for (const char *s = nh_parts[p->index].path; *s; s++) {
        x = (x ^ (uint8_t)*s) * 0x100000001b3u;
    }
    return (x ^ (uint64_t)nh_node(p)) * 0x100000001b3u;
}

void nh_console(nh_part *p, uint8_t byte) {
    nh_device *d = nh_acting(p, "nh_console");
    nh_hear(d, p->index, byte);
    nh_check_text(d, p->index);
    if (p->index == nh_chain && d->node + 1 < nh_nodes) {
        nh_device *next = nh_device_at(d->node + 1);
        nh_post(next, nh_time_of(d) + NH_LINK_DELAY, p->index, byte);
        nh_story_next(next);
    }
}

void nh_radio(nh_part *p, const void *bytes, size_t length) {
    nh_device *d = nh_acting(p, "nh_radio");
    if (length > NH_RADIO_BYTES) {
        nh_die("`%s`: a packet of %zu bytes through the air, %d fit", nh_parts[p->index].path, length, NH_RADIO_BYTES);
    }
    nh_tape *air = nh_tape_at(d, NH_AIR);
    nh_wave w = {nh_time_of(d) + NH_LINK_DELAY, p->index, (uint32_t)length};
    /* A chip may be ahead of the others. */
    size_t place = 0;
    for (nh_wave other; place < air->length; place += sizeof other + other.length) {
        memcpy(&other, air->bytes + place, sizeof other);
        if (other.at > w.at) {
            break;
        }
    }
    nh_insert(air, place, &w, sizeof w);
    nh_insert(air, place + sizeof w, bytes, length);
    nh_story_next(d);
}

static void say(nh_part *p, bool fault, bool once, const char *format, va_list list) {
    char text[500];
    nh_device *d = nh_acting(p, fault ? "nh_fault" : once ? "nh_note_once" : "nh_note");
    if (once && !fault && !nh_first_time(d, p->index, format)) {
        return;
    }
    vsnprintf(text, sizeof text, format, list);
    if (fault && !nh_new_fault(d, p->index, format, text)) {
        return;
    }
    nh_write_line(d, nh_time_of(d), p->index, fault, text, strlen(text));
}

void nh_note(nh_part *p, const char *format, ...) {
    va_list list;
    va_start(list, format);
    say(p, false, false, format, list);
    va_end(list);
}

void nh_note_once(nh_part *p, const char *format, ...) {
    va_list list;
    va_start(list, format);
    say(p, false, true, format, list);
    va_end(list);
}

void nh_fault(nh_part *p, const char *format, ...) {
    va_list list;
    va_start(list, format);
    say(p, true, true, format, list);
    va_end(list);
}
