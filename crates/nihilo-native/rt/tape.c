/* tape.c - what grows during a run: consoles, log, pictures, curves, letters
 * between devices, the steps and expectations of a scenario. */
#include "core.h"

#include <stdlib.h>
#include <string.h>

/* Notes of one device. Faults are kept in any case; there is one of each. */
#define LINES_KEPT 10000

static nh_tape *tapes;

int nh_tape_count(void) {
    return NH_CONSOLES + nh_board.parts + nh_board.nets;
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

nh_tape *nh_curve_at(const nh_device *d, int net) {
    return nh_tape_at(d, NH_CONSOLES + nh_board.parts + net);
}

static void make_room(nh_tape *t, size_t count) {
    if (count <= t->room - t->length) {
        return;
    }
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
    nh_insert(t, t->length, bytes, count);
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
void nh_log(nh_device *d, nh_time at, int part, bool fault, const char *text, size_t length) {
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

bool nh_first_time(nh_device *d, int part, const char *format) {
    uint64_t key = 14695981039346656037u;
    for (const char *c = format; *c; c++) {
        key = (key ^ (uint8_t)*c) * 1099511628211u;
    }
    key = (key ^ (uint64_t)part) * 1099511628211u;
    nh_tape *t = nh_tape_at(d, NH_TOLD);
    for (size_t i = 0; i < t->length; i += sizeof key) {
        if (!memcmp(t->bytes + i, &key, sizeof key)) {
            return false;
        }
    }
    nh_add(t, &key, sizeof key);
    return true;
}

/* ---------------------------------------------------------------- pictures */

bool nh_still_shown(nh_device *d, int part, const nh_frame *f, nh_time *since) {
    uint64_t last = nh_part_at(d, part)->picture;
    if (!last) {
        return false;
    }
    const uint8_t *recorded = nh_tape_at(d, NH_PICTURES)->bytes + last - 1;
    nh_shot s;
    memcpy(&s, recorded, sizeof s);
    *since = s.at;
    return s.width == f->width && s.height == f->height && (s.channels == 3) == f->rgb &&
           !memcmp(recorded + sizeof s, f->pixels, (size_t)s.width * s.height * s.channels);
}

/* A picture that has not changed is not recorded again. */
void nh_shoot(nh_device *d, int part) {
    nh_frame f;
    nh_time since;
    if (!nh_picture(d, part, &f) || nh_still_shown(d, part, &f, &since)) {
        return;
    }
    nh_shot shot = {d->now, part, f.width, f.height, f.rgb ? 3 : 1};
    nh_tape *t = nh_tape_at(d, NH_PICTURES);
    nh_part_at(d, part)->picture = t->length + 1;
    nh_add(t, &shot, sizeof shot);
    nh_add(t, f.pixels, (size_t)f.width * f.height * shot.channels);
}

/* ------------------------------------------------------------------ curves */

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
    nh_add(curve, &p, sizeof p);
}
