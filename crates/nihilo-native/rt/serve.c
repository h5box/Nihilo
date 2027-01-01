/* serve.c - the process behind a Session of src/session.rs.
 *
 * One request, one answer, over the socket that is standard input. A message is
 * its length (4 bytes, itself not counted), one byte that says what it is, and
 * numbers in the order of the bytes of this machine. An answer begins with the
 * present time. While a run takes long, BUSY comes now and then. The end of the
 * socket is the end of the process. */
#include "core.h"
#include "host.h"
#include "nh_acts.h"

#include <math.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define PROTOCOL 22

enum {
    START,
    RUN,
    BEGIN,
    FINISH,
    ACT,
    INJECT,
    HOLD,
    BREAK,
    VOLTS,
    SNAPSHOT,
    RESTORE,
    REPORT,
    FORGET,
    ALLOW,
    WORKED,
    COUNTS,
    HEAR,
    MOTION,
    MOVE,
    KNOBS,
    PARAMS,
    MEMORY,
    EVERY_PULSE,
    HEAT,
    GLOW,
    REQUESTS
};
enum { DONE, BUSY, REFUSED, UNSOLVED, STUCK };

static nh_tape request, answer;
static char refusal[300];
static bool started;

/* ---------------------------------------------------------------- messages */

static bool refuse(const char *format, ...) {
    va_list list;
    va_start(list, format);
    vsnprintf(refusal, sizeof refusal, format, list);
    va_end(list);
    return false;
}

static void receive(uint8_t *to, size_t size) {
    if (!nh_host_read(to, size)) {
        exit(0);
    }
}

static void put(const void *bytes, size_t size) {
    nh_add(&answer, bytes, size);
}

static void put_u32(uint32_t v) {
    put(&v, sizeof v);
}

static void put_u64(uint64_t v) {
    put(&v, sizeof v);
}

static void put_f64(double v) {
    put(&v, sizeof v);
}

static void put_text(const void *text, size_t size) {
    put_u32((uint32_t)size);
    put(text, size);
}

/* Room for length, kind and time, which finish_answer() fills in. */
static void begin_answer(void) {
    static const uint8_t head[13];
    answer.length = 0;
    put(head, sizeof head);
}

static void send_answer(uint8_t kind) {
    uint32_t length = (uint32_t)(answer.length - 4);
    nh_time now = started ? nh_device_at(0)->now : 0;
    if (answer.length - 4 > UINT32_MAX) {
        nh_die("an answer of %zu bytes is too long", answer.length);
    }
    memcpy(answer.bytes, &length, 4);
    answer.bytes[4] = kind;
    memcpy(answer.bytes + 5, &now, 8);
    if (!nh_host_write(answer.bytes, answer.length)) {
        exit(0);
    }
}

/* What is left of a request. `bad`: it was shorter than it should be. */
typedef struct reader {
    const uint8_t *at, *end;
    bool bad;
} reader;

static const uint8_t *get(reader *r, size_t size) {
    static const uint8_t nothing[8];
    if ((size_t)(r->end - r->at) < size) {
        r->bad = true;
        r->at = r->end;
        return size <= sizeof nothing ? nothing : NULL;
    }
    r->at += size;
    return r->at - size;
}

static uint8_t get_u8(reader *r) {
    return *get(r, 1);
}

static uint32_t get_u32(reader *r) {
    uint32_t v;
    memcpy(&v, get(r, sizeof v), sizeof v);
    return v;
}

static int32_t get_i32(reader *r) {
    return (int32_t)get_u32(r);
}

static uint64_t get_u64(reader *r) {
    uint64_t v;
    memcpy(&v, get(r, sizeof v), sizeof v);
    return v;
}

static double get_f64(reader *r) {
    double v;
    memcpy(&v, get(r, sizeof v), sizeof v);
    return v;
}

/* A request ends where it should. */
static bool complete(const reader *r) {
    return r->bad || r->at != r->end ? refuse("a request of the wrong length") : true;
}

/* ------------------------------------------------------------ watching over */

volatile sig_atomic_t nh_beat;
static int patience; /* quarters of a second of computing in one place */

static void say_where(const char *what) {
    char text[400];
    const char *path = nh_here.path, *place = nh_here.what;
    int n = snprintf(text, sizeof text, path ? "%s of `%s`: %s\n" : "%s%s: %s\n", place ? place : "the runtime",
                     path ? path : "", what);
    nh_host_cry(text, n < (int)sizeof text ? (size_t)n : sizeof text - 1);
}

static void on_tick(void) {
    static uint64_t seen;
    static int still;
    still = nh_here.count == seen ? still + 1 : 0;
    seen = nh_here.count;
    /* Nobody has said BUSY since the last time: a sign of life of its own, see session/link.rs. */
    if (nh_beat) {
        nh_host_cry("\x16", 1);
    }
    nh_beat = 1;
    if (patience && still >= patience && nh_here.what) {
        say_where("does not come to an end");
        nh_host_end(3);
    }
}

void nh_say_busy(void) {
    nh_beat = 0;
    begin_answer();
    send_answer(BUSY);
}

/* ------------------------------------------------------------------ report */

static void put_log(nh_device *d) {
    const nh_tape *t = nh_tape_at(d, NH_LOG);
    nh_line line;
    uint64_t hushed = 0;
    for (int part = 0; part < nh_board.parts; part++) {
        hushed += nh_part_at(d, part)->hushed > 0;
    }
    put_u64(d->lines + hushed);
    for (size_t i = 0; i < t->length; i += sizeof line + line.length) {
        memcpy(&line, t->bytes + i, sizeof line);
        put_u64(line.at);
        put_u32((uint32_t)line.part);
        put_u32(line.fault);
        put_text(t->bytes + i + sizeof line, line.length);
    }
    for (int part = 0; part < nh_board.parts; part++) {
        uint64_t more = nh_part_at(d, part)->hushed;
        if (more) {
            char text[120];
            int length = snprintf(text, sizeof text, "%llu more like these, with other numbers or names, are not shown",
                                  (unsigned long long)more);
            put_u64(d->now);
            put_u32((uint32_t)part);
            put_u32(true);
            put_text(text, (size_t)length);
        }
    }
    put_u64(d->lines_lost);
}

static void put_consoles(nh_device *d) {
    for (int part = 0; part < nh_board.parts; part++) {
        const nh_tape *t = nh_console_at(d, part), *lines = nh_lines_at(d, part);
        put_text(t->bytes, t->length);
        put_u64(nh_part_at(d, part)->heard);
        put_text(lines->bytes, lines->length);
    }
}

typedef struct stats {
    nh_net_stats *nets;
    nh_pin_stats *pins;
    nh_part_stats *parts;
    nh_supply_stats supply;
} stats;

static stats take_stats(nh_device *d) {
    stats s = {calloc((size_t)nh_board.nets + 1, sizeof *s.nets),
               calloc((size_t)nh_board.pins + 1, sizeof *s.pins),
               calloc((size_t)nh_board.parts + 1, sizeof *s.parts),
               {0, 0, 0, 0}};
    if (!s.nets || !s.pins || !s.parts) {
        nh_die("out of memory");
    }
    nh_circuit_stats(nh_circuit_at(d), d->now, s.nets, s.pins, s.parts, &s.supply);
    for (int i = 0; i < nh_board.parts; i++) {
        /* What goes out through a shaft does not warm the part. No model gives more than it has taken. */
        double heat = s.parts[i].joules - nh_shaft_work(d, i);
        s.parts[i].joules = heat > 0 ? heat : 0;
    }
    return s;
}

static void drop_stats(stats *s) {
    free(s->nets);
    free(s->pins);
    free(s->parts);
}

static void put_stats(nh_device *d) {
    stats s = take_stats(d);
    put(&s.supply, sizeof s.supply);
    put(s.parts, (size_t)nh_board.parts * sizeof *s.parts);
    for (int i = 0; i < nh_board.pins; i++) {
        put_u32((nh_has_held(d, i) ? 1 : 0) | (nh_has_raised(d, i) ? 2 : 0) | (nh_has_hung(d, i) ? 4 : 0));
    }
    put(s.pins, (size_t)nh_board.pins * sizeof *s.pins);
    put(s.nets, (size_t)nh_board.nets * sizeof *s.nets);
    for (int i = 0; i < nh_board.nets; i++) {
        put_f64(nh_shaft_look(d, i).fastest);
    }
    drop_stats(&s);
}

/* Of the parts that have told something, each with a 1 in front, then a 0. */
static void put_tellings(nh_device *d) {
    for (int part = 0; part < nh_board.parts; part++) {
        const nh_telling *t = nh_telling_at(d, part);
        if (t->told) {
            put_u32(1);
            put_u32((uint32_t)part);
            put_f64(t->now);
            put_f64(t->low);
            put_f64(t->high);
        }
    }
    put_u32(0);
}

/* What firmware does to pins of the debugger, to pins that are no outputs, and to memory, each with a 1 in front, then
 * a 0. */
static void put_habits(nh_device *d) {
    for (int i = 0; i < NH_DEBUG_PINS; i++) {
        const nh_debug *k = nh_debug_at(d, i);
        if (k->off) {
            put_u32(1);
            put_u32((uint32_t)k->pin);
            put_u64(k->after);
        }
    }
    put_u32(0);
    for (int pin = 0; pin < nh_board.pins; pin++) {
        nh_time unseen = *nh_unseen_at(d, pin);
        if (unseen && unseen != NH_NEVER) {
            put_u32(1);
            put_u32((uint32_t)pin);
            put_u64(unseen - 1);
        }
    }
    put_u32(0);
    int strained = nh_circuit_strained();
    nh_strain *strains = calloc((size_t)strained + 1, sizeof *strains);
    if (!strains) {
        nh_die("out of memory");
    }
    nh_circuit_strains(nh_circuit_at(d), d->now, strains);
    for (int i = 0; i < strained; i++) {
        put_u32(1);
        put_u32((uint32_t)strains[i].part);
        put_u32((uint32_t)strains[i].element);
        for (int w = 0; w < NH_WIDTHS; w++) {
            put_f64(strains[i].worst[w].joules);
            put_f64(strains[i].worst[w].volts);
            put_u64(strains[i].worst[w].from);
        }
    }
    put_u32(0);
    free(strains);
    const nh_tape *worn = nh_tape_at(d, NH_WORN);
    for (size_t i = 0; i < worn->length / sizeof(nh_wear); i++) {
        const nh_wear *w = (const nh_wear *)worn->bytes + i;
        put_u32(1);
        put_u32((uint32_t)w->part);
        put_u32(w->at);
        put_u32(w->bytes);
        put_u64(w->times);
        put_f64(w->cycles);
        for (int n = 0; n < NH_WEAR_TIMES; n++) {
            put_u64(w->last[n]);
        }
    }
    put_u32(0);
}

/* The cores that have firmware, each with a 1 in front, then a 0. */
static void put_cores(nh_device *d) {
    for (int core = 0; core < nh_board.cores; core++) {
        const nh_firmware *f = nh_programs[core].firmware;
        const nh_core *k = nh_core_at(d, core);
        if (!f) {
            continue;
        }
        put_u32(1);
        put_u32((uint32_t)nh_chips[core]);
        put_u64(nh_core_busy(d, core));
        nh_stretch s = nh_core_stretch(d, core);
        put_u64(s.longest);
        put_u64(s.from);
        put_u64(s.other);
        put_u64(s.times);
        put_u64(k->instructions);
        put_u32(k->sp_min);
        put_u32(k->watched);
        put_u32(k->bites);
        for (int i = 0; i < NH_BITES_TOLD; i++) {
            put_u64(k->bitten[i]);
        }
        put_u32(nh_programs[core].bytes);
        put_u32(f->flash_size);
        put_u32(f->ram_base);
        put_u32(f->stack_top);
        put_u32(f->stack_limit);
    }
    put_u32(0);
}

static void put_picture(const nh_shot *s, const uint8_t *pixels) {
    put(s, sizeof *s);
    put_text(pixels, (size_t)s->width * s->height * s->channels);
}

/* What was recorded, then what every display shows now. */
static void put_pictures(nh_device *d) {
    const nh_tape *t = nh_tape_at(d, NH_PICTURES);
    nh_shot s;
    for (size_t i = 0, size; i < t->length; i += sizeof s + size) {
        memcpy(&s, t->bytes + i, sizeof s);
        size = (size_t)s.width * s.height * s.channels;
        put_u32(1);
        put_picture(&s, t->bytes + i + sizeof s);
    }
    for (int part = 0; part < nh_board.parts; part++) {
        nh_frame f;
        nh_time since;
        if (!nh_parts[part].model || !nh_parts[part].model->frame || !nh_picture(d, part, &f) ||
            (nh_still_shown(d, part, &f, &since) && since == d->now)) {
            continue;
        }
        s = (nh_shot){d->now, part, f.width, f.height, f.rgb ? 3 : 1};
        put_u32(1);
        put_picture(&s, f.pixels);
    }
    put_u32(0);
}

static void add_point(void *to, nh_time t, double volts) {
    nh_tape *more = to;
    nh_point p = {t, volts};
    nh_add(more, &p, sizeof p);
}

/* Every curve goes on to the present moment. */
static void put_curves(nh_device *d) {
    const nh_tape *traced = nh_tape_at(d, NH_TRACED);
    put_u32((uint32_t)(traced->length / sizeof(int32_t)));
    put_u64(d->curve_step);
    for (size_t i = 0; i < traced->length; i += sizeof(int32_t)) {
        int32_t net;
        memcpy(&net, traced->bytes + i, sizeof net);
        const nh_tape *t = nh_curve_at(d, net);
        nh_tape more = {NULL, 0, 0};
        nh_circuit_rest(nh_circuit_at(d), d->now, net, add_point, &more);
        nh_point recorded, first;
        memcpy(&recorded, t->bytes + t->length - sizeof recorded, sizeof recorded);
        size_t from = 0;
        for (; from < more.length; from += sizeof first) {
            memcpy(&first, more.bytes + from, sizeof first);
            if (first.at > recorded.at) {
                break;
            }
        }
        put_u32((uint32_t)net);
        put_u32((uint32_t)(t->length + more.length - from));
        put(t->bytes, t->length);
        if (from < more.length) {
            put(more.bytes + from, more.length - from);
        }
        free(more.bytes);
    }
}

/* What it has taken from each supply, and where it has left what it had been tried with. */
static void put_ranges(const nh_device *d) {
    const nh_circuit *c = nh_circuit_at((nh_device *)d);
    for (int net = 0; net < nh_board.nets; net++) {
        double amps = nh_circuit_taken(c, d->now, net);
        if (!isnan(amps)) {
            put_u32(1);
            put_u32((uint32_t)net);
            put_f64(amps);
        }
    }
    put_u32(0);
    nh_left left = nh_circuit_left(c, d->now);
    put_u32(left.there);
    if (left.there) {
        put_u64(left.at);
        put_u32((uint32_t)left.net);
        put_u32(left.taken);
        put_f64(left.number);
    }
}

/* With what is not over yet, which may still become another event. */
static void put_events(nh_device *d) {
    nh_tape *t = nh_tape_at(d, NH_EVENTS);
    size_t length = t->length;
    nh_last_gates(d);
    put_text(t->bytes, t->length);
    nh_cut(t, length, t->length - length);
}

static bool report(reader *r) {
    if (!complete(r)) {
        return false;
    }
    for (int node = 0; node < nh_nodes; node++) {
        nh_device *d = nh_device_at(node);
        put_u64(d->origin);
        put_u64(d->counted_from);
        put_log(d);
        put_consoles(d);
        put_stats(d);
        put_tellings(d);
        put_habits(d);
        put_cores(d);
        put_pictures(d);
        put_curves(d);
        const nh_tape *readings = nh_tape_at(d, NH_READINGS);
        put_text(readings->bytes, readings->length);
        put_events(d);
        put_u64(d->unread);
        put_ranges(d);
        const nh_tape *seen = nh_tape_at(d, NH_SEEN);
        put_text(seen->bytes, seen->length);
    }
    return true;
}

/* A report without what was said and recorded, which grows with every second. */
static bool counts(reader *r) {
    if (!complete(r)) {
        return false;
    }
    for (int node = 0; node < nh_nodes; node++) {
        nh_device *d = nh_device_at(node);
        put_u64(d->origin);
        put_u64(d->counted_from);
        put_u64(0); /* lines of the log */
        put_u64(0); /* lost ones */
        for (int part = 0; part < nh_board.parts; part++) {
            put_text("", 0);
            put_u64(0);
            put_text("", 0);
        }
        put_stats(d);
        put_tellings(d);
        put_habits(d);
        put_cores(d);
        put_u32(0); /* pictures */
        put_u32(0); /* curves */
        put_u64(d->curve_step);
        put_text("", 0); /* readings */
        put_text("", 0); /* events */
        put_u64(0);
        put_ranges(d);
        put_text("", 0);
    }
    return true;
}

/* How every expectation stands, then the report. */
static bool finish(reader *r) {
    for (int node = 0; node < nh_nodes; node++) {
        nh_device *d = nh_device_at(node);
        size_t count = nh_tape_at(d, NH_CHECKS)->length / sizeof(nh_check);
        put_u32((uint32_t)count);
        for (size_t i = 0; i < count; i++) {
            nh_check k = nh_check_so_far(d, i);
            put_u32((uint32_t)k.source);
            put_u32((uint32_t)k.state);
            put_u32((uint32_t)k.held);
            put_u64(k.from);
            put_u64(k.at);
            put_f64(k.a);
            put_f64(k.b);
        }
    }
    return report(r);
}

/* --------------------------------------------------------------- requests */

/* The devices a request is for: one, or all of them for -1. */
static bool get_nodes(reader *r, int *first, int *last) {
    int node = get_i32(r);
    if (node < -1 || node >= nh_nodes) {
        return refuse("there is no node %d", node);
    }
    *first = node < 0 ? 0 : node;
    *last = node < 0 ? nh_nodes - 1 : node;
    return true;
}

/* So that sums of a few such times are times, and none is NH_NEVER. */
static bool thinkable(nh_time t) {
    return t <= NH_NEVER / 4 ? true : refuse("a time that no clock will show");
}

static bool in_range(const char *what, int index, int count) {
    return index >= 0 && index < count ? true : refuse("there is no %s %d", what, index);
}

static const double *get_values(reader *r, int count, double **copy) {
    const uint8_t *bytes = count ? get(r, (size_t)count * sizeof(double)) : NULL;
    double *values = calloc((size_t)count + 1, sizeof *values);
    if (!values) {
        nh_die("out of memory");
    }
    if (bytes) {
        memcpy(values, bytes, (size_t)count * sizeof *values);
    }
    *copy = values;
    return values;
}

static bool start(reader *r) {
    uint8_t fidelity = get_u8(r);
    if (fidelity > NH_FINE) {
        return false;
    }
    nh_setup s = {.fidelity = fidelity};
    uint32_t nodes = get_u32(r);
    int chain = get_i32(r);
    nh_backwards = get_u8(r);
    nh_witness = get_u8(r);
    nh_tight = get_u32(r);
    patience = (int)get_u32(r);
    s.ambient = get_f64(r);
    double *params, *knobs, *values;
    s.params = get_values(r, nh_board.params, &params);
    s.knobs = get_values(r, nh_board.knobs, &knobs);
    s.values = get_values(r, nh_board.values, &values);
    bool good = complete(r) && (nodes >= 1 && nodes <= 64 ? true : refuse("%u devices", nodes)) &&
                (nh_tight ? true : refuse("no room for recordings")) &&
                (chain < 0 || in_range("part", chain, nh_board.parts));
    if (good && chain >= 0 && !(nh_parts[chain].model && nh_parts[chain].model->console)) {
        good = refuse("`%s` is not a terminal", nh_parts[chain].path);
    }
    if (good) {
        nh_chain = chain;
        nh_make_devices((int)nodes);
        for (int i = 0; i < nh_nodes; i++) {
            nh_device_at(i)->node = i;
            nh_start(nh_device_at(i), &s);
        }
        started = true;
    }
    free(params);
    free(knobs);
    free(values);
    return good;
}

static bool run(reader *r) {
    nh_time until = get_u64(r);
    if (!complete(r) || !thinkable(until)) {
        return false;
    }
    if (until < nh_device_at(0)->now) {
        return refuse("that moment is over");
    }
    nh_run(until);
    return true;
}

/* A step without its time; the bytes to send stay in the request. */
static bool get_step(reader *r, nh_step *s, const uint8_t **text) {
    s->act = get_u8(r);
    s->index = get_i32(r);
    s->value = get_f64(r);
    s->span = get_u64(r);
    s->length = get_u32(r);
    *text = get(r, s->length);
    if (r->bad || !*text) {
        return refuse("a step of the wrong length");
    }
    if (!isfinite(s->value)) {
        return refuse("a value that is not a number");
    }
    if (!thinkable(s->span)) {
        return false;
    }
    switch (s->act) {
    case NH_SET:
    case NH_PULSE:
        return in_range("stimulus", s->index, nh_board.knobs);
    case NH_PARAM:
        return in_range("element parameter", s->index, nh_board.params);
    case NH_AMBIENT:
        return true;
    case NH_HANG:
        if (!in_range("part", s->index, nh_board.parts)) {
            return false;
        }
        if (nh_parts[s->index].core >= 0) {
            return true;
        }
        return refuse("`%s` has no program that could hang", nh_parts[s->index].path);
    case NH_SEND:
        if (!in_range("part", s->index, nh_board.parts)) {
            return false;
        }
        if (nh_parts[s->index].model && nh_parts[s->index].model->console) {
            return true;
        }
        return refuse("`%s` is not a terminal", nh_parts[s->index].path);
    default:
        return refuse("there is no action %d", s->act);
    }
}

static bool act(reader *r) {
    int first, last;
    nh_step s = {0};
    const uint8_t *text;
    if (!get_nodes(r, &first, &last) || !get_step(r, &s, &text) || !complete(r)) {
        return false;
    }
    for (int i = first; i <= last; i++) {
        nh_device *d = nh_device_at(i);
        d->acted = d->now;
        nh_do(d, &s, text);
    }
    return true;
}

static bool get_steps(reader *r, nh_time origin) {
    nh_time before = 0;
    for (uint32_t count = get_u32(r); count; count--) {
        int first, last;
        nh_step s = {0};
        const uint8_t *text;
        if (!get_nodes(r, &first, &last)) {
            return false;
        }
        nh_time at = get_u64(r);
        if (!get_step(r, &s, &text) || !thinkable(at)) {
            return false;
        }
        if (at < before) {
            return refuse("steps that are not in the order of time");
        }
        before = at;
        s.at = origin + at;
        for (int i = first; i <= last; i++) {
            nh_tape *texts = nh_tape_at(nh_device_at(i), NH_TEXTS);
            s.text = (uint32_t)texts->length;
            nh_add(texts, text, s.length);
            nh_add(nh_tape_at(nh_device_at(i), NH_STEPS), &s, sizeof s);
        }
    }
    return true;
}

static bool sensible(const nh_check *k) {
    if (k->kind < NH_RECEIVED || k->kind > NH_SHOWS_THROUGHOUT) {
        return refuse("there is no expectation %d", k->kind);
    }
    if (k->kind == NH_VOLTS || k->kind == NH_EDGES) {
        return in_range("net", k->index, nh_board.nets);
    }
    if (!in_range("part", k->index, nh_board.parts)) {
        return false;
    }
    if (nh_of_pixels(k) && !(nh_parts[k->index].model && nh_parts[k->index].model->frame)) {
        return refuse("`%s` is not a display", nh_parts[k->index].path);
    }
    if (k->kind == NH_STAYS && !(nh_parts[k->index].model && nh_parts[k->index].model->font)) {
        return refuse("nothing can be read on `%s`", nh_parts[k->index].path);
    }
    if (k->kind == NH_BUSY && nh_parts[k->index].core < 0) {
        return refuse("`%s` has no program", nh_parts[k->index].path);
    }
    if (nh_of_colors(k) && !(k->low >= 0 && k->low <= 0xffffff && k->high >= 0 && k->high <= 0xffffff)) {
        return refuse("a colour that is none");
    }
    return true;
}

/* Width and height, then 3 bytes for each point. */
static bool is_picture(const uint8_t *bytes, uint32_t length) {
    uint16_t size[2];
    if (length < sizeof size) {
        return refuse("a picture of the wrong length");
    }
    memcpy(size, bytes, sizeof size);
    size_t points = (size_t)size[0] * size[1];
    if (!points || size[0] >= 8192 || size[1] >= 8192 || points > NH_FRAME_BYTES) {
        return refuse("no display has %d x %d points", size[0], size[1]);
    }
    return length == sizeof size + 3 * points || refuse("a picture of the wrong length");
}

static bool get_checks(reader *r, nh_time origin) {
    for (uint32_t count = get_u32(r); count; count--) {
        int first, last;
        nh_check k = {.a = 0, .b = 0};
        if (!get_nodes(r, &first, &last)) {
            return false;
        }
        k.source = get_i32(r);
        k.kind = get_u8(r);
        k.index = get_i32(r);
        nh_time from = get_u64(r), to = get_u64(r);
        k.from = origin + from;
        k.to = origin + to;
        k.low = get_f64(r);
        k.high = get_f64(r);
        k.length = get_u32(r);
        const uint8_t *text = get(r, k.length);
        if (r->bad || !text || !sensible(&k)) {
            return *refusal ? false : refuse("an expectation of the wrong length");
        }
        if (nh_of_picture(&k) && !is_picture(text, k.length)) {
            return false;
        }
        if (from > to) {
            return refuse("a window that ends before it begins");
        }
        if (!thinkable(to)) {
            return false;
        }
        if ((nh_of_pixels(&k) && k.kind != NH_BLINKS) || k.kind == NH_WARMTH) {
            k.a = INFINITY;
            k.b = -INFINITY;
        }
        for (int i = first; i <= last; i++) {
            nh_tape *texts = nh_tape_at(nh_device_at(i), NH_TEXTS);
            k.text = (uint32_t)texts->length;
            nh_add(texts, text, k.length);
            nh_add(nh_tape_at(nh_device_at(i), NH_CHECKS), &k, sizeof k);
        }
    }
    return true;
}

static bool get_traced(reader *r) {
    for (uint32_t count = get_u32(r); count; count--) {
        int32_t net = get_i32(r);
        if (r->bad || !in_range("net", net, nh_board.nets)) {
            return *refusal ? false : refuse("a list of nets of the wrong length");
        }
        for (int i = 0; i < nh_nodes; i++) {
            nh_add(nh_tape_at(nh_device_at(i), NH_TRACED), &net, sizeof net);
        }
    }
    return true;
}

/* Nets that somebody looks at: all others may leave out what nobody hears. */
static bool get_eyed(reader *r) {
    for (int i = 0; i < nh_nodes; i++) {
        nh_eye(nh_device_at(i), -1);
    }
    for (uint32_t count = get_u32(r); count; count--) {
        int32_t net = get_i32(r);
        if (r->bad || !in_range("net", net, nh_board.nets)) {
            return *refusal ? false : refuse("a list of nets of the wrong length");
        }
        for (int i = 0; i < nh_nodes; i++) {
            nh_eye(nh_device_at(i), net);
        }
    }
    return true;
}

/* Where joints are put, and things. */
static bool get_poses(reader *r) {
    uint32_t poses = get_u32(r);
    if (poses && !nh_moves) {
        return refuse("there are no bodies");
    }
    for (; poses; poses--) {
        int link = get_i32(r);
        double angle = get_f64(r);
        for (int i = 0; i < nh_nodes; i++) {
            if (r->bad || !isfinite(angle) || !nh_moves->place(nh_device_at(i), link, angle)) {
                return refuse("there is no joint %d that could be put to %g", link, angle);
            }
        }
    }
    uint32_t things = get_u32(r);
    if (things && !nh_moves) {
        return refuse("there are no bodies");
    }
    for (; things; things--) {
        int link = get_i32(r);
        double pose[7];
        for (int i = 0; i < 7; i++) {
            pose[i] = get_f64(r);
        }
        for (int i = 0; i < nh_nodes; i++) {
            if (r->bad || !nh_moves->put(nh_device_at(i), link, pose)) {
                return refuse("there is nothing loose at %d that could stand there", link);
            }
        }
    }
    return true;
}

/* What pushes and holds them. `now`: at once, else as the scenario comes to it. */
static bool get_acts(reader *r, nh_time origin, bool now) {
    uint32_t acts = get_u32(r);
    if (acts && !nh_moves) {
        return refuse("there are no bodies");
    }
    nh_time before = 0;
    for (; acts; acts--) {
        nh_act a = {0};
        nh_time from = get_u64(r), until = get_u64(r);
        a.deed = get_u8(r);
        a.link = get_i32(r);
        a.torque = get_f64(r);
        for (int i = 0; i < 3; i++) {
            a.force[i] = get_f64(r);
        }
        for (int i = 0; i < 3; i++) {
            a.point[i] = get_f64(r);
        }
        a.thing.angle = get_f64(r);
        a.thing.side = get_i32(r);
        a.thing.stiffness = get_f64(r);
        a.thing.lever = get_f64(r);
        if (a.deed == NH_PINCH && !(a.thing.stiffness > 0 && a.thing.lever > 0)) {
            return refuse("a thing in the way gives way without a force");
        }
        if (r->bad || a.deed > NH_PINCH || !nh_moves->has(a.link)) {
            return refuse("something is done to a joint that there is not");
        }
        if (now && from) {
            return refuse("what is done to the bodies now cannot begin later");
        }
        if (from < before || !thinkable(from) || (until != NH_NEVER && !thinkable(until))) {
            return *refusal ? false : refuse("what is done to the bodies is not in the order of time");
        }
        before = from;
        a.from = origin + from;
        a.until = until == NH_NEVER ? NH_NEVER : origin + until;
        for (int i = 0; i < nh_nodes; i++) {
            if (now) {
                nh_moves->act(nh_device_at(i), &a);
            } else {
                nh_add(nh_tape_at(nh_device_at(i), NH_ACTS), &a, sizeof a);
            }
        }
    }
    return true;
}

/* What a small form has been tried with. */
static bool get_ranges(reader *r) {
    uint32_t count = get_u32(r);
    nh_within *all = calloc((size_t)count + 1, sizeof *all);
    if (count > (uint32_t)nh_board.nets || !all) {
        free(all);
        return refuse("ranges of %u nets", count);
    }
    bool good = true;
    for (uint32_t i = 0; i < count; i++) {
        all[i].net = get_i32(r);
        all[i].low = get_f64(r);
        all[i].high = get_f64(r);
        all[i].amps = get_f64(r);
        good = good && in_range("net", all[i].net, nh_board.nets);
    }
    for (int i = 0; good && i < nh_nodes; i++) {
        nh_device *d = nh_device_at(i);
        good = nh_circuit_within(nh_circuit_at(d), d->now, (int)count, all) || refuse("this is no small form");
    }
    free(all);
    return good;
}

static bool begin(reader *r) {
    nh_time length = get_u64(r), origin = nh_device_at(0)->now;
    double ambient = get_f64(r);
    nh_time look_every = get_u64(r);
    bool reads = get_u8(r);
    int beside = get_u8(r) - 1;
    if (!thinkable(length)) {
        return false;
    }
    if (beside > 1) {
        return refuse("readings more than one step off");
    }
    for (int i = 0; i < nh_nodes; i++) {
        nh_clear_story(nh_device_at(i));
    }
    bool good = get_ranges(r) && get_traced(r) && get_eyed(r) && get_steps(r, origin) && get_checks(r, origin) &&
                get_poses(r) && get_acts(r, origin, false) && complete(r);
    for (int i = 0; i < nh_nodes; i++) {
        nh_device *d = nh_device_at(i);
        if (!good) {
            nh_clear_story(d);
        }
        nh_begin(d, length, ambient, look_every, reads, beside);
    }
    return good;
}

static bool inject(reader *r) {
    int first, last, net;
    if (!get_nodes(r, &first, &last)) {
        return false;
    }
    net = get_i32(r);
    nh_injection what;
    memset(&what, 0, sizeof what); /* the circuit keeps it, padding included */
    what.kind = get_u8(r);
    what.volts = get_f64(r);
    what.amplitude = get_f64(r);
    what.hertz = get_f64(r);
    what.farads = get_f64(r);
    what.ohms = get_f64(r);
    if (!complete(r) || !in_range("net", net, nh_board.nets) ||
        !in_range("injection", what.kind, NH_INJ_DISCHARGE + 1)) {
        return false;
    }
    for (int i = first; i <= last; i++) {
        nh_device *d = nh_device_at(i);
        nh_circuit_inject(nh_circuit_at(d), d->now, net, &what);
        nh_talk_touch(d, net, &what);
        nh_disturbed(d);
        d->acted = d->now;
    }
    return true;
}

static bool hold(reader *r) {
    int first, last;
    if (!get_nodes(r, &first, &last)) {
        return false;
    }
    bool on = get_u8(r);
    if (!complete(r)) {
        return false;
    }
    if (!nh_board.cores) {
        return refuse("there is no microcontroller");
    }
    for (int i = first; i <= last; i++) {
        nh_device_at(i)->acted = nh_device_at(i)->now;
        nh_hold(nh_device_at(i), on);
    }
    return true;
}

/* As a debugger does while the program runs: puts these bytes into the RAM of a chip, then tells what stands there. */
static bool memory(reader *r) {
    int first, last;
    if (!get_nodes(r, &first, &last)) {
        return false;
    }
    int part = get_i32(r), core = 0;
    uint32_t address = get_u32(r), told = get_u32(r), length = get_u32(r);
    const uint8_t *bytes = get(r, length);
    if (!complete(r) || !in_range("part", part, nh_board.parts)) {
        return false;
    }
    while (core < nh_board.cores && nh_chips[core] != part) {
        core++;
    }
    const nh_firmware *f = core < nh_board.cores ? nh_programs[core].firmware : NULL;
    if (!f) {
        return refuse("`%s` has no program", nh_parts[part].path);
    }
    uint32_t at = address - f->ram_base, most = told > length ? told : length;
    if (address < f->ram_base || at > f->ram_size || most > f->ram_size - at) {
        return refuse("`%s` has no RAM at 0x%08x", nh_parts[part].path, address);
    }
    for (int i = first; i <= last; i++) {
        nh_device *d = nh_device_at(i);
        uint8_t *ram = f->ram(nh_state_at(d, part)) + at;
        if (length) {
            memcpy(ram, bytes, length);
            d->acted = d->now;
        }
        put(ram, told);
    }
    return true;
}

static bool breaks(reader *r) {
    int first, last;
    if (!get_nodes(r, &first, &last)) {
        return false;
    }
    int part = get_i32(r), how = get_u8(r);
    if (!complete(r) || !in_range("part", part, nh_board.parts) || !in_range("ailment", how, NH_STANDS_STILL + 1)) {
        return false;
    }
    for (int i = first; i <= last; i++) {
        nh_device *d = nh_device_at(i);
        const char *why;
        d->acted = d->now;
        if (!nh_break(d, part, (nh_ailment)how, &why)) {
            return refuse("nothing can become of `%s` in node %d: %s", nh_parts[part].path, i, why);
        }
    }
    return true;
}

static bool volts(reader *r) {
    int node = get_i32(r), net = get_i32(r);
    if (!complete(r) || !in_range("node", node, nh_nodes) || !in_range("net", net, nh_board.nets)) {
        return false;
    }
    nh_device *d = nh_device_at(node);
    put_f64(nh_circuit_volts(nh_circuit_at(d), d->now, net));
    return true;
}

/* What each stimulus is at this moment. */
static bool knobs(reader *r) {
    int node = get_i32(r);
    if (!complete(r) || !in_range("node", node, nh_nodes)) {
        return false;
    }
    nh_device *d = nh_device_at(node);
    for (int i = 0; i < nh_board.knobs; i++) {
        put_f64(nh_knob_now(d, i));
    }
    return true;
}

/* What parameters of elements are at this moment, and with -1 - i in place of i how full the battery is that i belongs
 * to. */
static bool params(reader *r) {
    int node = get_i32(r), count = get_i32(r);
    if (r->bad || !in_range("node", node, nh_nodes)) {
        return false;
    }
    nh_device *d = nh_device_at(node);
    for (int k = 0; k < count; k++) {
        int i = get_i32(r), param = i < 0 ? -1 - i : i;
        if (r->bad || !in_range("parameter", param, nh_board.params)) {
            return false;
        }
        const nh_circuit *c = nh_circuit_at(d);
        put_f64(i < 0 ? nh_circuit_charge(c, d->now, param) : nh_circuit_param_now(c, d->now, param));
    }
    return complete(r);
}

static bool forget(reader *r) {
    if (!complete(r)) {
        return false;
    }
    for (int i = 0; i < nh_nodes; i++) {
        nh_forget(nh_device_at(i));
    }
    return true;
}

/* -------------------------------------------------------------- snapshots */

/* Terminal of the chain, then block and tapes of every device. */
static bool snapshot(reader *r) {
    if (!complete(r)) {
        return false;
    }
    put_u32((uint32_t)nh_chain);
    for (int node = 0; node < nh_nodes; node++) {
        const nh_device *d = nh_device_at(node);
        put(d, nh_at.size);
        for (int i = 0; i < nh_tape_count(); i++) {
            put_u64(nh_tape_at(d, i)->length);
        }
        for (int i = 0; i < nh_tape_count(); i++) {
            put(nh_tape_at(d, i)->bytes, nh_tape_at(d, i)->length);
        }
    }
    return true;
}

/* Skips one device; false when it is not all there. */
static bool skip_device(reader *r) {
    uint64_t total = 0;
    get(r, nh_at.size);
    for (int i = 0; i < nh_tape_count(); i++) {
        uint64_t length = get_u64(r);
        if (r->bad || length > (uint64_t)(r->end - r->at) - total) {
            return false;
        }
        total += length;
    }
    get(r, total);
    return !r->bad;
}

static void load_device(reader *r, nh_device *d) {
    memcpy(d, get(r, nh_at.size), nh_at.size);
    reader lengths = *r;
    get(r, (size_t)nh_tape_count() * sizeof(uint64_t));
    for (int i = 0; i < nh_tape_count(); i++) {
        nh_tape *t = nh_tape_at(d, i);
        size_t length = get_u64(&lengths);
        t->length = 0;
        nh_add(t, get(r, length), length);
    }
}

static bool restore(reader *r) {
    int chain = get_i32(r);
    reader ahead = *r;
    for (int i = 0; i < nh_nodes; i++) {
        if (!skip_device(&ahead)) {
            return refuse("this snapshot is from another image or number of devices");
        }
    }
    if (!complete(&ahead) || chain < -1 || chain >= nh_board.parts) {
        return refuse("this snapshot is from another image or number of devices");
    }
    nh_chain = chain;
    for (int i = 0; i < nh_nodes; i++) {
        load_device(r, nh_device_at(i));
    }
    nh_circuit_changed();
    nh_recover();
    nh_count_anew();
    return true;
}

/* ------------------------------------------------------------------ patience */

static bool allow(reader *r) {
    double at_once = get_f64(r), per_second = get_f64(r);
    if (!complete(r)) {
        return false;
    }
    nh_done.at_once = at_once;
    nh_done.per_second = per_second;
    return true;
}

static bool worked(reader *r) {
    if (!complete(r)) {
        return false;
    }
    put_u64(nh_worked());
    put_u64(nh_done.since);
    return true;
}

/* Notes and what terminals have received since the last time, and forgets them: for runs without
 * an end. */
static bool hear(reader *r) {
    if (!complete(r)) {
        return false;
    }
    for (int i = 0; i < nh_nodes; i++) {
        nh_device *d = nh_device_at(i);
        put_log(d);
        for (int part = 0; part < nh_board.parts; part++) {
            put_text(nh_console_at(d, part)->bytes, nh_console_at(d, part)->length);
        }
        nh_forget_words(d);
    }
    return true;
}

/* The bridges leave their mean. */
/* The heat of some parts since the start or the last RESET, J, device by device. */
static int *get_parts(reader *r, int *count) {
    *count = get_i32(r);
    int *part = calloc(*count > 0 ? (size_t)*count + 1 : 1, sizeof *part);
    if (!part) {
        nh_die("out of memory");
    }
    bool good = *count >= 0;
    for (int i = 0; good && i < *count; i++) {
        part[i] = get_i32(r);
        good = !r->bad && in_range("part", part[i], nh_board.parts);
    }
    if (good) {
        return part;
    }
    free(part);
    return NULL;
}

static void add_heat(nh_tape *to, const int *part, int count) {
    for (int node = 0; node < nh_nodes; node++) {
        stats s = take_stats(nh_device_at(node));
        for (int i = 0; i < count; i++) {
            nh_add(to, &s.parts[part[i]].joules, sizeof(double));
        }
        drop_stats(&s);
    }
}

static bool heat(reader *r) {
    int count, *part = get_parts(r, &count);
    bool good = part && complete(r);
    if (good) {
        add_heat(&answer, part, count);
    }
    free(part);
    return good;
}

/* Runs from one of these moments to the next and tells the heat at each: a device that sleeps is over with the way
 * between two of them long before a message has come and gone. */
static bool glow(reader *r) {
    /* Not the answer: whoever takes long says meanwhile that it is busy. */
    static nh_tape heats;
    heats.length = 0;
    int count, *part = get_parts(r, &count);
    bool good = part;
    while (good && r->at < r->end) {
        nh_time until = get_u64(r);
        good = !r->bad && thinkable(until);
        if (good && until < nh_device_at(0)->now) {
            good = refuse("that moment is over");
        }
        if (good) {
            if (!nh_run(until)) {
                break;
            }
            add_heat(&heats, part, count);
        }
    }
    put(heats.bytes, heats.length);
    free(part);
    return good;
}

static bool every_pulse(reader *r) {
    if (!complete(r)) {
        return false;
    }
    for (int i = 0; i < nh_nodes; i++) {
        nh_device *d = nh_device_at(i);
        nh_circuit_every_pulse(nh_circuit_at(d), d->now);
        nh_disturbed(d);
        d->acted = d->now;
    }
    return true;
}

/* Moves bodies now. */
static bool move(reader *r) {
    return get_poses(r) && get_acts(r, nh_device_at(0)->now, true) && complete(r);
}

/* Moments as body.c records them. On demand all but the last are forgotten then. */
static bool motion(reader *r) {
    bool forget = get_u8(r);
    if (!complete(r) || !nh_moves) {
        return *refusal ? false : refuse("there are no bodies");
    }
    for (int i = 0; i < nh_nodes; i++) {
        nh_device *d = nh_device_at(i);
        const nh_tape *t = nh_tape_at(d, NH_MOTION);
        put_u64(d->origin);
        put_u32(nh_moves->unsolved(d));
        put_text(t->bytes, t->length);
        if (forget) {
            nh_moves->forget(d);
        }
    }
    return true;
}

/* -------------------------------------------------------------------- main */

/* Who is speaking: protocol, design, sizes, and what each part can do. */
static void greet(void) {
    begin_answer();
    put("nihilo", 6);
    put_u32(PROTOCOL);
    put_text(nh_board.identity, strlen(nh_board.identity));
    put_u32((uint32_t)nh_board.params);
    put_u32((uint32_t)nh_board.knobs);
    put_u32((uint32_t)nh_board.values);
    put_u32((uint32_t)nh_board.pins);
    put_u32((uint32_t)nh_board.nets);
    put_u32((uint32_t)nh_board.parts);
    for (int i = 0; i < nh_board.parts; i++) {
        const nh_model *m = nh_parts[i].model;
        uint8_t talents = (uint8_t)((m && m->console ? 1 : 0) | (m && m->frame ? 2 : 0));
        put(&talents, 1);
    }
    send_answer(DONE);
}

static void serve(void) {
    static bool (*const handlers[REQUESTS])(reader *) = {
        [START] = start,
        [RUN] = run,
        [BEGIN] = begin,
        [FINISH] = finish,
        [ACT] = act,
        [INJECT] = inject,
        [HOLD] = hold,
        [BREAK] = breaks,
        [VOLTS] = volts,
        [SNAPSHOT] = snapshot,
        [RESTORE] = restore,
        [REPORT] = report,
        [FORGET] = forget,
        [ALLOW] = allow,
        [WORKED] = worked,
        [COUNTS] = counts,
        [HEAR] = hear,
        [MOTION] = motion,
        [MOVE] = move,
        [KNOBS] = knobs,
        [PARAMS] = params,
        [MEMORY] = memory,
        [EVERY_PULSE] = every_pulse,
        [HEAT] = heat,
        [GLOW] = glow,
    };
    uint32_t length;
    receive((uint8_t *)&length, sizeof length);
    request.length = 0;
    if (length > request.room) {
        free(request.bytes);
        request.bytes = malloc(length);
        request.room = request.bytes ? length : 0;
    }
    if (!length || !request.bytes) {
        nh_die("a request of %u bytes", length);
    }
    receive(request.bytes, length);
    reader r = {request.bytes + 1, request.bytes + length, false};
    uint8_t what = request.bytes[0];
    bool good;
    *refusal = 0;
    begin_answer();
    if (what >= REQUESTS || started != (what != START)) {
        good = refuse("request %d comes at the wrong time", what);
    } else {
        good = handlers[what](&r);
    }
    nh_here.what = NULL;
    const char *trouble = nh_trouble();
    if (trouble || !good) {
        begin_answer();
        put(trouble ? trouble : refusal, strlen(trouble ? trouble : refusal));
    }
    bool unsolved = trouble && nh_unsolved();
    send_answer(unsolved ? UNSOLVED : trouble ? STUCK : good ? DONE : REFUSED);
}

int main(void) {
    if (!nh_host_begin()) {
        nh_die("no way to answer");
    }
    nh_host_watch(on_tick, say_where);
    nh_lay_out();
    greet();
    for (;;) {
        serve();
    }
}
