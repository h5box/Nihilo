/* tape.c - what grows during a run: consoles, log, pictures, curves, letters
 * between devices, packets in the air, the steps and expectations of a scenario. */
#include "core.h"

#include <math.h>
#include <stdlib.h>
#include <string.h>

/* Notes of one device. Faults are kept in any case; there is one of each. */
#define LINES_KEPT 10000
/* Bytes of pictures. When there are more, looks become rarer. */
#define PICTURES_KEPT ((size_t)32 << 20)
/* Points of all curves together. When there are more, the longest is thinned out. */
#define POINTS_KEPT ((size_t)4 << 20)
/* Around so many moments that somebody will look at it stays as it was. */
#define MOMENTS 64

static nh_tape *tapes;
size_t nh_tight = 1;

int nh_tape_count(void) {
    return NH_CONSOLES + 2 * nh_board.parts + nh_board.nets;
}

void nh_make_tapes(int nodes) {
    tapes = calloc((size_t)nodes * (size_t)nh_tape_count(), sizeof *tapes);
    if (!tapes) {
        nh_die("out of memory");
    }
}

nh_tape *nh_tape_at(const nh_device *d, int tape) {
    return &tapes[d->node * nh_tape_count() + tape];
}

nh_tape *nh_console_at(const nh_device *d, int part) {
    return nh_tape_at(d, NH_CONSOLES + part);
}

nh_tape *nh_lines_at(const nh_device *d, int part) {
    return nh_tape_at(d, NH_CONSOLES + nh_board.parts + part);
}

nh_tape *nh_curve_at(const nh_device *d, int net) {
    return nh_tape_at(d, NH_CONSOLES + 2 * nh_board.parts + net);
}

static __attribute__((noinline)) void grow(nh_tape *t, size_t count) {
    size_t room = t->room ? t->room : 64;
    while (room - t->length < count) {
        room *= 2;
    }
    uint8_t *bytes = realloc(t->bytes, room);
    if (!bytes) {
        nh_die("out of memory after %zu bytes of recordings", t->length);
    }
    t->bytes = bytes;
    t->room = room;
}

static void make_room(nh_tape *t, size_t count) {
    if (count > t->room - t->length) {
        grow(t, count);
    }
}

void nh_insert(nh_tape *t, size_t at, const void *bytes, size_t count) {
    if (!count) {
        return;
    }
    make_room(t, count);
    memmove(t->bytes + at + count, t->bytes + at, t->length - at);
    memcpy(t->bytes + at, bytes, count);
    t->length += count;
}

void nh_add(nh_tape *t, const void *bytes, size_t count) {
    if (!count) {
        return;
    }
    make_room(t, count);
    memcpy(t->bytes + t->length, bytes, count);
    t->length += count;
}

void nh_cut(nh_tape *t, size_t at, size_t count) {
    t->length -= count;
    memmove(t->bytes + at, t->bytes + at + count, t->length - at);
}

/* A terminal that is not on yet gets its letters before one that the neighbour
 * has already sent. */
void nh_post(nh_device *d, nh_time at, int part, uint8_t byte) {
    nh_tape *link = nh_tape_at(d, NH_LINK);
    nh_letter letter = {at, part, byte}, other;
    size_t place = link->length;
    while (place && (memcpy(&other, link->bytes + place - sizeof other, sizeof other), other.at > at)) {
        place -= sizeof other;
    }
    nh_insert(link, place, &letter, sizeof letter);
}

/* --------------------------------------------------------------------- log */

/* Behind everything that is not later. */
void nh_write_line(nh_device *d, nh_time at, int part, bool fault, const char *text, size_t length) {
    if (d->lines >= LINES_KEPT && !fault) {
        d->lines_lost++;
        return;
    }
    nh_tape *t = nh_tape_at(d, NH_LOG);
    nh_line line = {at, part, fault, length};
    size_t place = t->length;
    if (at < d->last_line) {
        nh_line other;
        for (place = 0; memcpy(&other, t->bytes + place, sizeof other), other.at <= at;) {
            place += sizeof other + other.length;
        }
    } else {
        d->last_line = at;
    }
    nh_insert(t, place, &line, sizeof line);
    nh_insert(t, place + sizeof line, text, length);
    d->lines++;
}

/* Distinct texts of one (part, fault, format) kind shown before a single summary line counts the rest. */
#define SAME_KIND_KEPT 10

static uint64_t hash_key(int part, bool fault, const char *text) {
    uint64_t key = 14695981039346656037u;
    for (const char *c = text; *c; c++) {
        key = (key ^ (uint8_t)*c) * 1099511628211u;
    }
    key = (key ^ (uint64_t)part) * 1099511628211u;
    return (key ^ (uint64_t)fault) * 1099511628211u;
}

bool nh_first_time(nh_device *d, int part, const char *format) {
    uint64_t key = hash_key(part, false, format);
    nh_tape *t = nh_tape_at(d, NH_TOLD);
    for (size_t i = 0; i < t->length; i += sizeof key) {
        if (!memcmp(t->bytes + i, &key, sizeof key)) {
            return false;
        }
    }
    nh_add(t, &key, sizeof key);
    return true;
}

bool nh_say_first(nh_device *d, nh_time at, int part, bool fault, const char *format, const char *text) {
    uint64_t text_key = hash_key(part, fault, text);
    nh_tape *told = nh_tape_at(d, NH_TOLD);
    for (size_t i = 0; i < told->length; i += sizeof text_key) {
        if (!memcmp(told->bytes + i, &text_key, sizeof text_key)) {
            return false;
        }
    }
    uint64_t kind_key = hash_key(part, fault, format);
    nh_tape *kinds = nh_tape_at(d, NH_KINDS);
    nh_told_kind k;
    size_t place = kinds->length;
    for (size_t i = 0; i < kinds->length; i += sizeof k) {
        memcpy(&k, kinds->bytes + i, sizeof k);
        if (k.key == kind_key) {
            place = i;
            break;
        }
    }
    if (place == kinds->length) {
        memset(&k, 0, sizeof k);
        k.key = kind_key;
        k.part = part;
        k.fault = fault;
        size_t len = strlen(text);
        if (len >= sizeof k.sample) {
            len = sizeof k.sample - 1;
        }
        memcpy(k.sample, text, len);
        k.sample[len] = '\0';
        nh_add(kinds, &k, sizeof k);
    }
    if (k.shown < SAME_KIND_KEPT) {
        nh_add(told, &text_key, sizeof text_key);
        k.shown++;
        memcpy(kinds->bytes + place, &k, sizeof k);
        return true;
    }
    k.suppressed++;
    k.last_at = at;
    memcpy(kinds->bytes + place, &k, sizeof k);
    return false;
}

void nh_clear_suppressed(nh_device *d) {
    nh_tape *kinds = nh_tape_at(d, NH_KINDS);
    nh_told_kind k;
    for (size_t i = 0; i < kinds->length; i += sizeof k) {
        memcpy(&k, kinds->bytes + i, sizeof k);
        k.suppressed = 0;
        memcpy(kinds->bytes + i, &k, sizeof k);
    }
}

/* A byte of a console, which may end a line. */
void nh_hear(nh_device *d, int part, uint8_t byte) {
    nh_time now = nh_time_of(d);
    nh_add(nh_console_at(d, part), &byte, 1);
    nh_part_at(d, part)->heard = now;
    if (byte == '\n') {
        nh_add(nh_lines_at(d, part), &now, sizeof now);
    }
}

/* ---------------------------------------------------------------- pictures */

static size_t bytes_of(const nh_shot *s) {
    return (size_t)s->width * s->height * s->channels;
}

/* Whether this is what is on the tape as the last one of its display. */
static bool shows_the_same(nh_device *d, const nh_tape *t, const nh_shot *s, const uint8_t *pixels, nh_time *since) {
    uint64_t last = nh_part_at(d, s->part)->picture;
    if (!last) {
        return false;
    }
    nh_shot l;
    memcpy(&l, t->bytes + last - 1, sizeof l);
    *since = l.at;
    return l.width == s->width && l.height == s->height && l.channels == s->channels &&
           !memcmp(t->bytes + last - 1 + sizeof l, pixels, bytes_of(s));
}

static nh_shot shot_of(const nh_device *d, int part, const nh_frame *f) {
    return (nh_shot){d->now, part, f->width, f->height, f->rgb ? 3 : 1};
}

bool nh_still_shown(nh_device *d, int part, const nh_frame *f, nh_time *since) {
    nh_shot s = shot_of(d, part, f);
    return shows_the_same(d, nh_tape_at(d, NH_PICTURES), &s, f->pixels, since);
}

/* A picture that has not changed is not recorded again. */
static void put_shot(nh_device *d, nh_tape *t, const nh_shot *s, const uint8_t *pixels) {
    nh_time since;
    if (shows_the_same(d, t, s, pixels, &since)) {
        return;
    }
    nh_part_at(d, s->part)->picture = t->length + 1;
    nh_add(t, s, sizeof *s);
    nh_add(t, pixels, bytes_of(s));
}

/* As if there had been only every second look from the beginning. What another one
 * saw counts for the next that is left, unless the picture has changed until then. */
static void look_less(nh_device *d) {
    nh_time between = d->look_every;
    d->look_every *= 2;
    nh_tape *t = nh_tape_at(d, NH_PICTURES), left = {NULL, 0, 0};
    for (int part = 0; part < nh_board.parts; part++) {
        nh_part_at(d, part)->picture = 0;
    }
    nh_shot s, other;
    for (size_t i = 0; i < t->length; i += sizeof s + bytes_of(&s)) {
        memcpy(&s, t->bytes + i, sizeof s);
        const uint8_t *pixels = t->bytes + i + sizeof s;
        bool counts = true;
        if ((s.at - d->origin) % d->look_every) {
            s.at += between;
            for (size_t k = i + sizeof s + bytes_of(&s); counts && k < t->length;
                 k += sizeof other + bytes_of(&other)) {
                memcpy(&other, t->bytes + k, sizeof other);
                if (other.at > s.at) {
                    break;
                }
                counts = other.part != s.part;
            }
        }
        if (counts) {
            put_shot(d, &left, &s, pixels);
        }
    }
    free(t->bytes);
    *t = left;
}

void nh_look(nh_device *d) {
    nh_tape *t = nh_tape_at(d, NH_PICTURES);
    for (int part = 0; part < nh_board.parts; part++) {
        nh_frame f;
        if (nh_parts[part].model && nh_parts[part].model->frame && nh_picture(d, part, &f)) {
            nh_shot s = shot_of(d, part, &f);
            put_shot(d, t, &s, f.pixels);
        }
    }
    nh_time looks = (d->now - d->origin) / d->look_every;
    if (t->length > PICTURES_KEPT / nh_tight && looks % 2 == 0) {
        look_less(d);
        looks /= 2;
    }
    nh_time next = d->origin + (looks + 1) * d->look_every;
    d->next_look = next <= d->end ? next : NH_NEVER;
}

/* ------------------------------------------------------------------ curves */

static int earlier(const void *a, const void *b) {
    const nh_time *s = a, *t = b;
    return (*s > *t) - (*s < *t);
}

/* What people want to see closely, in the order of time: faults, what the scenario
 * did, and when it was decided whether a promise holds. */
static int moments_of(const nh_device *d, nh_time *out) {
    int count = 0;
    const nh_tape *log = nh_tape_at(d, NH_LOG);
    nh_line l;
    for (size_t i = 0; i < log->length && count < MOMENTS; i += sizeof l + l.length) {
        memcpy(&l, log->bytes + i, sizeof l);
        if (l.fault) {
            out[count++] = l.at;
        }
    }
    const nh_step *steps = (const nh_step *)(const void *)nh_tape_at(d, NH_STEPS)->bytes;
    for (uint64_t i = 0; i < d->steps_done && count < MOMENTS; i++) {
        out[count++] = steps[i].at;
    }
    const nh_tape *checks = nh_tape_at(d, NH_CHECKS);
    const nh_check *k = (const nh_check *)(const void *)checks->bytes;
    for (size_t left = checks->length / sizeof *k; left && count < MOMENTS; left--, k++) {
        if (k->state == NH_DECIDED) {
            out[count++] = k->at;
        }
    }
    qsort(out, (size_t)count, sizeof *out, earlier);
    return count;
}

static void put_point(nh_tape *t, nh_point p) {
    nh_add(t, &p, sizeof p);
}

/* What a stretch of a curve comes down to: one pulse with the lowest, the highest and
 * the mean voltage of it. */
typedef struct pulse {
    nh_time from;
    double low, high, area;
} pulse;

static void begin_pulse(pulse *p, nh_time from) {
    *p = (pulse){from, INFINITY, -INFINITY, 0};
}

static void end_pulse(nh_tape *out, pulse *p, nh_time to) {
    if (to > p->from) {
        put_point(out, (nh_point){p->from, p->low});
        if (p->high > p->low) {
            double span = (double)(to - p->from), share = (p->area / span - p->low) / (p->high - p->low);
            nh_time turn = to - (nh_time)(fmin(fmax(share, 0), 1) * span);
            put_point(out, (nh_point){turn, p->low});
            put_point(out, (nh_point){turn, p->high});
        }
        put_point(out, (nh_point){to, p->high});
    }
    begin_pulse(p, to);
}

static void cover(pulse *p, nh_point a, nh_point b) {
    p->low = fmin(p->low, fmin(a.volts, b.volts));
    p->high = fmax(p->high, fmax(a.volts, b.volts));
    p->area += (a.volts + b.volts) / 2 * (double)(b.at - a.at);
}

static nh_point halfway(nh_point a, nh_point b, nh_time t) {
    return (nh_point){t, a.volts + (b.volts - a.volts) * ((double)(t - a.at) / (double)(b.at - a.at))};
}

/* The curve goes straight from a to b. A step ends where the next pulse begins; whole
 * steps of a straight line stay a line. */
static void go_on(nh_tape *out, pulse *p, nh_point a, nh_point b, nh_time origin, nh_time step) {
    nh_time begun = (a.at - origin) % step;
    nh_time first = begun ? a.at - begun + step : a.at, last = b.at - (b.at - origin) % step;
    if (begun && b.at >= first) {
        nh_point c = halfway(a, b, first);
        cover(p, a, c);
        end_pulse(out, p, first);
        a = c;
    }
    if (last > first) {
        nh_point c = halfway(a, b, last);
        put_point(out, a);
        put_point(out, c);
        begin_pulse(p, last);
        a = c;
    }
    /* A jump at the border of two pulses is in neither of them. */
    if (b.at > p->from) {
        cover(p, a, b);
    }
}

/* Index of the first point that is not earlier. */
static size_t find(const nh_point *p, size_t count, nh_time t) {
    size_t from = 0;
    while (from < count) {
        size_t middle = from + (count - from) / 2;
        if (p[middle].at < t) {
            from = middle + 1;
        } else {
            count = middle;
        }
    }
    return from;
}

/* Leaves the curve as it was at its beginning, at its end and around the moments of
 * the scenario, and reduces the rest to pulses. A stretch of those lies between two
 * points without a voltage. */
static void thin(nh_device *d, nh_tape *curve) {
    const nh_point *p = (const nh_point *)(const void *)curve->bytes;
    size_t count = curve->length / sizeof *p;
    size_t share = POINTS_KEPT / nh_tight / (nh_tape_at(d, NH_TRACED)->length / sizeof(int32_t));
    nh_time moments[MOMENTS];
    size_t begins[MOMENTS];
    int number = moments_of(d, moments), next = 0;
    size_t around = share / 2 / (size_t)(number + 5);
    around = around ? around : 1; /* the end of a curve is never in a stretch */
    size_t until = 4 * around;
    for (int i = 0; i < number; i++) {
        size_t place = find(p, count, moments[i]);
        begins[i] = place > around / 8 ? place - around / 8 : 0;
    }
    while ((p[count - 1].at - d->origin) / d->curve_step > share / 16) {
        d->curve_step *= 2;
    }
    nh_tape out = {NULL, 0, 0};
    pulse gathered = {0, 0, 0, 0};
    bool was_coarse = false, coarse = false;
    nh_point last = p[0];
    for (size_t i = 0; i < count; i++) {
        if (isnan(p[i].volts)) {
            was_coarse = !was_coarse;
            continue;
        }
        for (; next < number && begins[next] <= i; next++) {
            until = begins[next] + around > until ? begins[next] + around : until;
        }
        bool fine = !was_coarse && (i < until || i + around >= count);
        if (coarse || !fine) {
            if (!coarse) {
                put_point(&out, (nh_point){last.at, NAN});
                begin_pulse(&gathered, last.at);
            }
            go_on(&out, &gathered, last, p[i], d->origin, d->curve_step);
            if (fine) {
                end_pulse(&out, &gathered, p[i].at);
                put_point(&out, (nh_point){p[i].at, NAN});
            }
            coarse = !fine;
        }
        if (fine) {
            put_point(&out, p[i]);
        }
        last = p[i];
    }
    d->points -= count - out.length / sizeof *p;
    free(curve->bytes);
    *curve = out;
}

static __attribute__((noinline)) void thin_the_longest(nh_device *d) {
    const nh_tape *traced = nh_tape_at(d, NH_TRACED);
    nh_tape *longest = NULL;
    for (size_t i = 0; i < traced->length; i += sizeof(int32_t)) {
        int32_t net;
        memcpy(&net, traced->bytes + i, sizeof net);
        nh_tape *t = nh_curve_at(d, net);
        if (!longest || t->length > longest->length) {
            longest = t;
        }
    }
    thin(d, longest);
}

void nh_trace(nh_circuit *c, int net, nh_time t, double volts) {
    nh_device *d = (nh_device *)((uint8_t *)c - nh_at.circuit);
    nh_tape *curve = nh_curve_at(d, net);
    nh_point p = {t, volts}, last;
    if (curve->length) {
        memcpy(&last, curve->bytes + curve->length - sizeof last, sizeof last);
        if (last.at > t) {
            nh_die("the circuit draws the curve of net %d backwards in time", net);
        }
        if (last.at == t && last.volts == volts) {
            return;
        }
    }
    put_point(curve, p);
    if (++d->points * nh_tight > POINTS_KEPT) {
        thin_the_longest(d);
    }
}
