#include "bench.h"

#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { MAX_PINS = 64, MAX_VALUES = 64, MAX_TEXT = 65536 };

struct nh_part {
    bench *b;
};

typedef struct bench_shaft {
    nh_time at;
    double angle, speed, torque, inertia, low, high;
    bool stops;
} bench_shaft;

struct bench {
    nh_part part;
    const nh_model *m;
    void *state;
    bool on;
    nh_time now, wake;
    int pins;
    nh_out wire[MAX_PINS], drive[MAX_PINS], pull[MAX_PINS];
    bool pulled_up[MAX_PINS], level[MAX_PINS], told[MAX_PINS];
    double volts[MAX_PINS], load[MAX_PINS];
    double param[MAX_VALUES], stimulus[MAX_VALUES], tuned[MAX_VALUES];
    bench_shaft shaft[MAX_PINS];
    double ambient;
    bool settling;
    int moves;  /* of the state, one for each call of the model */
    bool fixed; /* it stays where it is: translated code is under way */
    int edges, room, faults;
    bench_edge *edge;
    uint8_t *pixels;
    char said[MAX_TEXT], log[MAX_TEXT];
};

bench *bench_new(const nh_model *m, int pins) {
    bench *b = calloc(1, sizeof *b);
    b->part.b = b;
    b->m = m;
    b->pins = pins;
    b->wake = NH_NEVER;
    b->ambient = 25;
    for (int i = 0; i < MAX_VALUES; i++)
        b->stimulus[i] = b->tuned[i] = NAN;
    for (int i = 0; i < MAX_PINS; i++)
        b->volts[i] = NAN;
    b->state = calloc(1, m->state_size + 1);
    return b;
}

void bench_free(bench *b) {
    free(b->state);
    free(b->edge);
    free(b->pixels);
    free(b);
}

/* The state at a new address, the old one spoiled. */
static void *moved(bench *b) {
    b->moves++;
    if (b->fixed)
        return b->state;
    void *next = malloc(b->m->state_size + 1);
    memcpy(next, b->state, b->m->state_size);
    memset(b->state, 0xa5, b->m->state_size);
    free(b->state);
    return b->state = next;
}

static bool resolve(const bench *b, int pin) {
    if (b->wire[pin])
        return b->wire[pin] == NH_HIGH;
    if (b->on && b->drive[pin])
        return b->drive[pin] == NH_HIGH;
    if (b->on && b->pull[pin])
        return b->pull[pin] == NH_HIGH;
    return b->pulled_up[pin];
}

/* Brings levels up to date and reports changes until nothing moves. */
static void settle(bench *b) {
    if (b->settling)
        return;
    b->settling = true;
    for (int pin = 0, quiet = 0, turns = 0; quiet < b->pins; pin = (pin + 1) % b->pins, turns++) {
        bench_check(turns < 100000, "wires come to rest", __FILE__, __LINE__);
        bool level = resolve(b, pin);
        if (level != b->level[pin]) {
            b->level[pin] = level;
            if (b->edges == b->room)
                b->edge = realloc(b->edge, sizeof *b->edge * (size_t)(b->room = b->room ? 2 * b->room : 1024));
            b->edge[b->edges++] = (bench_edge){b->now, pin, level};
        }
        if (b->on && b->told[pin] != level) {
            b->told[pin] = level;
            if (b->m->edge)
                b->m->edge(&b->part, moved(b), pin, level);
            quiet = 0;
        } else {
            quiet++;
        }
    }
    b->settling = false;
}

void bench_param(bench *b, int index, double value) {
    b->param[index] = value;
}

void bench_ambient(bench *b, double celsius) {
    b->ambient = celsius;
}

void bench_stimulus(bench *b, int index, double value) {
    b->stimulus[index] = value;
    if (b->on && b->m->stimulus)
        b->m->stimulus(&b->part, moved(b), index, value);
    settle(b);
}

void bench_power(bench *b, bool on) {
    if (on == b->on)
        return;
    b->on = on;
    memset(b->told, 0, sizeof b->told);
    if (on) {
        memset(b->state, 0, b->m->state_size);
        for (int i = 0; i < b->pins; i++)
            b->level[i] = resolve(b, i);
    }
    if (b->m->power)
        b->m->power(&b->part, moved(b), on);
    if (!on) {
        memset(b->drive, 0, sizeof b->drive);
        memset(b->pull, 0, sizeof b->pull);
        memset(b->load, 0, sizeof b->load);
        for (int i = 0; i < MAX_VALUES; i++)
            b->tuned[i] = NAN;
        b->wake = NH_NEVER;
    }
    settle(b);
}

void bench_wire(bench *b, int pin, nh_out level) {
    b->wire[pin] = level;
    settle(b);
}

void bench_pull_up(bench *b, int pin) {
    b->pulled_up[pin] = true;
    settle(b);
}

void bench_volts(bench *b, int pin, double volts) {
    b->volts[pin] = volts;
}

void bench_console(bench *b, uint8_t byte) {
    if (b->on && b->m->console)
        b->m->console(&b->part, moved(b), byte);
    settle(b);
}

void bench_run(bench *b, nh_time t) {
    while (b->wake <= t) {
        if (b->wake > b->now)
            b->now = b->wake;
        b->wake = NH_NEVER;
        b->m->wake(&b->part, moved(b));
        settle(b);
    }
    if (t > b->now)
        b->now = t;
}

nh_time bench_now(const bench *b) {
    return b->now;
}
nh_out bench_drives(const bench *b, int pin) {
    return b->drive[pin];
}
nh_out bench_pulls(const bench *b, int pin) {
    return b->pull[pin];
}
bool bench_level(const bench *b, int pin) {
    return b->level[pin];
}
double bench_load(const bench *b, int pin) {
    return b->load[pin];
}
double bench_tuned(const bench *b, int element_param) {
    return b->tuned[element_param];
}
void *bench_state(bench *b) {
    return b->state;
}

nh_frame bench_frame(bench *b) {
    nh_frame f = {0};
    if (!b->pixels)
        b->pixels = malloc(NH_FRAME_BYTES);
    memset(b->pixels, 0, NH_FRAME_BYTES);
    f.pixels = b->pixels;
    if (b->on)
        b->m->frame(&b->part, b->state, &f);
    return f;
}

int bench_edges(const bench *b, const bench_edge **list) {
    *list = b->edge;
    return b->edges;
}

int bench_i2c_write(bench *b, int port, const uint8_t *bytes, int n, bool stop) {
    int done = -1;
    if (b->m->i2c_start(&b->part, moved(b), port, false))
        for (done = 0; done < n && b->m->i2c_write(&b->part, moved(b), port, bytes[done]);)
            done++;
    if (stop && b->m->i2c_stop)
        b->m->i2c_stop(&b->part, moved(b), port);
    settle(b);
    return done;
}

int bench_i2c_read(bench *b, int port, uint8_t *bytes, int n) {
    bool ack = b->m->i2c_start(&b->part, moved(b), port, true);
    for (int i = 0; ack && i < n; i++)
        bytes[i] = b->m->i2c_read(&b->part, moved(b), port);
    if (b->m->i2c_stop)
        b->m->i2c_stop(&b->part, moved(b), port);
    settle(b);
    return ack ? n : -1;
}

bool bench_i2c_general(bench *b, int port, uint8_t byte) {
    bool ack = b->m->i2c_general(&b->part, moved(b), port, byte);
    settle(b);
    return ack;
}

const char *bench_said(const bench *b) {
    return b->said;
}
const char *bench_log(const bench *b) {
    return b->log;
}
int bench_faults(const bench *b) {
    return b->faults;
}

void bench_check(bool ok, const char *text, const char *file, int line) {
    if (ok)
        return;
    printf("%s:%d: not true: %s\n", file, line, text);
    exit(1);
}

void bench_near(double value, double want, double error, const char *text, const char *file, int line) {
    if (fabs(value - want) <= error)
        return;
    printf("%s:%d: %s is %.9g, not %.9g\n", file, line, text, value, want);
    exit(1);
}

/* ---------------------------------------------------- services of nh_model.h */

nh_time nh_now(const nh_part *p) {
    return p->b->now;
}
void nh_wake_at(nh_part *p, nh_time t) {
    p->b->wake = t;
}
void nh_drive(nh_part *p, int pin, nh_out out) {
    p->b->drive[pin] = out;
}
void nh_pull(nh_part *p, int pin, nh_out pull) {
    p->b->pull[pin] = pull;
}
bool nh_level(nh_part *p, int pin) {
    return p->b->level[pin];
}
double nh_volts(nh_part *p, int pin) {
    double v = p->b->volts[pin];
    return isnan(v) ? (p->b->level[pin] ? 3.3 : 0) : v;
}
void nh_load(nh_part *p, int pin, double amps) {
    p->b->load[pin] = amps;
}

/* A shaft on its own: nothing but the part hangs on it. */
static bench_shaft *shaft_of(nh_part *p, int pin) {
    bench_shaft *s = &p->b->shaft[pin];
    double t = (double)(p->b->now - s->at) * 1e-12;
    s->at = p->b->now;
    if (!(s->inertia > 0))
        return s;
    double faster = s->torque / s->inertia, to = s->angle + (s->speed + faster * t / 2) * t;
    s->speed += faster * t;
    bool stands = s->stops && (to < s->low || to > s->high);
    s->angle = !stands ? to : to < s->low ? s->low : s->high;
    s->speed = stands ? 0 : s->speed;
    return s;
}
double nh_angle(nh_part *p, int pin) {
    return shaft_of(p, pin)->angle;
}
double nh_speed(nh_part *p, int pin) {
    return shaft_of(p, pin)->speed;
}
void nh_torque(nh_part *p, int pin, double newton_metres) {
    shaft_of(p, pin)->torque = newton_metres;
}
void nh_inertia(nh_part *p, int pin, double kgm2) {
    shaft_of(p, pin)->inertia = kgm2;
}
void nh_stops(nh_part *p, int pin, double lowest, double highest) {
    bench_shaft *s = shaft_of(p, pin);
    bench_check(lowest <= highest, "the stops are in order, for which the runtime ends otherwise", __FILE__, __LINE__);
    s->stops = true;
    s->low = lowest;
    s->high = highest;
}
nh_shaft_load nh_on_shaft(nh_part *p, int pin) {
    (void)p, (void)pin;
    return (nh_shaft_load){0, 0};
}

double nh_stimulus(nh_part *p, int index) {
    double v = p->b->stimulus[index];
    return isnan(v) ? p->b->ambient : v;
}
double nh_param(nh_part *p, int index) {
    return p->b->param[index];
}
double nh_ambient(nh_part *p) {
    return p->b->ambient;
}
int nh_node(const nh_part *p) {
    (void)p;
    return 0;
}
void nh_tune(nh_part *p, int param, double value) {
    p->b->tuned[param] = value;
}

void nh_console(nh_part *p, uint8_t byte) {
    size_t n = strlen(p->b->said);
    if (n + 1 < MAX_TEXT)
        p->b->said[n] = (char)byte;
}

static void add_line(bench *b, const char *mark, const char *format, va_list args) {
    size_t n = strlen(b->log);
    n += (size_t)snprintf(b->log + n, MAX_TEXT - n, "%.9f %s", (double)b->now * 1e-12, mark);
    if (n < MAX_TEXT)
        n += (size_t)vsnprintf(b->log + n, MAX_TEXT - n, format, args);
    if (n < MAX_TEXT)
        snprintf(b->log + n, MAX_TEXT - n, "\n");
}

void nh_note(nh_part *p, const char *format, ...) {
    va_list args;
    va_start(args, format);
    add_line(p->b, "", format, args);
    va_end(args);
}

void nh_fault(nh_part *p, const char *format, ...) {
    va_list args;
    va_start(args, format);
    add_line(p->b, "FAULT ", format, args);
    va_end(args);
    p->b->faults++;
}
