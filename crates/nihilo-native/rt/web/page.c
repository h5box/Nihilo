/* page.c - what a page calls. serve.c as it is, but for its endless loop: the page takes one turn at a time.
 *
 * What is read here is read without side effects, see nh_circuit.h. */
#include "page.h"

#define main nh_main
#include "serve.c"
#undef main

#define PAGE(name) __attribute__((export_name(name)))

/* As main() of serve.c before its loop. The greeting lies in the answer. */
PAGE("begin") void page_begin(void) {
    nh_page_edges = calloc((size_t)nh_board.pins + 1, sizeof *nh_page_edges);
    if (!nh_page_edges) {
        nh_die("out of memory");
    }
    nh_lay_out();
    greet();
}

PAGE("request") uint8_t *page_request(void) {
    return nh_page_in;
}
PAGE("room") size_t page_room(void) {
    return sizeof nh_page_in;
}

/* One question, one answer. */
PAGE("turn") size_t page_turn(void) {
    nh_page_in_at = 0;
    serve();
    return nh_page_out_size;
}

PAGE("answer") const uint8_t *page_answer(void) {
    return nh_page_out;
}

/* Seconds since the start. */
PAGE("now") double page_now(void) {
    return (double)nh_device_at(0)->now * 1e-12;
}

PAGE("volts") double page_volts(int net) {
    nh_device *d = nh_device_at(0);
    return nh_circuit_volts(nh_circuit_at(d), d->now, net);
}

/* Current through the element that this parameter belongs to. */
PAGE("amps") double page_amps(int param) {
    nh_device *d = nh_device_at(0);
    return nh_circuit_amps(nh_circuit_at(d), d->now, param);
}

/* To be asked before the start. False when it listens to too many already. */
PAGE("listen") bool page_listen(int pin) {
    return nh_tone_watch(pin);
}
static double duty;
PAGE("hertz") double page_hertz(int pin) {
    return nh_tone(pin, nh_device_at(0)->now, &duty);
}
PAGE("duty") double page_duty(void) {
    return duty;
}

/* What a part shows: 0 if it was never on, else its rows from top to bottom, one byte for a dot or three. */
static nh_frame shown;
PAGE("picture") const uint8_t *page_picture(int part) {
    return nh_picture(nh_device_at(0), part, &shown) ? shown.pixels : NULL;
}
PAGE("wide") int page_wide(void) {
    return shown.width;
}
PAGE("high") int page_high(void) {
    return shown.height;
}
PAGE("colours") int page_colours(void) {
    return shown.rgb ? 3 : 1;
}

/* Where it has left first what the small form was tried with since the story began: the net, or -1. */
static nh_left beyond;
PAGE("beyond") int page_beyond(void) {
    nh_device *d = nh_device_at(0);
    beyond = nh_circuit_left(nh_circuit_at(d), d->now);
    return beyond.there ? beyond.net : -1;
}
/* A current that is taken from it, A, and not its voltage, V. */
PAGE("beyond_taken") bool page_beyond_taken(void) {
    return beyond.taken;
}
PAGE("beyond_number") double page_beyond_number(void) {
    return beyond.number;
}

/* Which part takes the time. The clock of a page goes in steps that are long beside most of what a part does. What is
 * going on when it steps gets the whole step: over a second that comes out right. */
double page_clock(void) __attribute__((import_module("page"), import_name("clock")));
bool nh_clocked;
static double *spent, stepped;
static const char *running;

static int slot(const char *path) {
    for (int part = 0; path && part < nh_board.parts; part++) {
        if (nh_parts[part].path == path) {
            return part + 1;
        }
    }
    return 0;
}

void nh_passed(const char *path) {
    double now = page_clock();
    if (now != stepped) {
        spent[slot(running)] += now - stepped;
        stepped = now;
    }
    running = path;
}

/* From now on, or no longer. */
PAGE("clocked") void page_clocked(bool on) {
    if (on) {
        free(spent);
        spent = calloc((size_t)nh_board.parts + 1, sizeof *spent);
        if (!spent) {
            nh_die("out of memory");
        }
        running = NULL;
        stepped = page_clock();
    }
    nh_clocked = on;
}
/* What it took since then, in the unit of the clock. -1: the circuit. */
PAGE("spent") double page_spent(int part) {
    return spent && part >= -1 && part < nh_board.parts ? spent[part + 1] : 0;
}
/* How often this pin was driven otherwise while the time was taken. */
PAGE("edges") double page_edges(int pin) {
    return pin >= 0 && pin < nh_board.pins ? (double)nh_page_edges[pin] : 0;
}
