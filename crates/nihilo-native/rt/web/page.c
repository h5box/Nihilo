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

/* Units of work since the start: which part of the time went into the circuit. */
PAGE("work") double page_work(void) {
    return (double)nh_circuit_work(nh_circuit_at(nh_device_at(0)));
}
