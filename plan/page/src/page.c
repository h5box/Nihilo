/* page.c - what the page calls. serve.c as it is, but for its endless loop: the page takes one turn at a time.
 *
 * What is read here is read without side effects, see nh_circuit.h. */
#define main nh_main
#include "serve.c"
#undef main

#define PAGE(name) __attribute__((export_name(name)))

extern uint8_t nh_page_in[], *nh_page_out;
extern size_t nh_page_in_at, nh_page_out_size;

/* As main() of serve.c before its loop. The greeting lies in the answer. */
PAGE("begin") void page_begin(void) {
    nh_lay_out();
    greet();
}

PAGE("request") uint8_t *page_request(void) {
    return nh_page_in;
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

/* The tone on a net: hertz, 0 for silence, and the share of a period that the buzzer is on. */
double nh_plain_hertz(const nh_circuit *c, nh_time t, int net, double *duty);
static double duty;
PAGE("hertz") double page_hertz(int net) {
    nh_device *d = nh_device_at(0);
    return nh_plain_hertz(nh_circuit_at(d), d->now, net, &duty);
}
PAGE("duty") double page_duty(void) {
    return duty;
}

/* The picture on a display, a byte for each pixel, or 0 if it was never on. */
PAGE("picture") const uint8_t *page_picture(int part) {
    nh_frame f;
    return nh_picture(nh_device_at(0), part, &f) ? f.pixels : NULL;
}

/* Where parts, pins and stimuli stand in the tables, by name. */
PAGE("part") int page_part(const char *path) {
    for (int i = 0; i < nh_board.parts; i++) {
        if (!strcmp(nh_parts[i].path, path)) {
            return i;
        }
    }
    return -1;
}
PAGE("pin") int page_pin(int part, const char *name) {
    for (int i = 0; i < nh_parts[part].pins; i++) {
        if (!strcmp(nh_pins[nh_parts[part].first_pin + i].name, name)) {
            return nh_parts[part].first_pin + i;
        }
    }
    return -1;
}
PAGE("net") int page_net(int pin) {
    return nh_pins[pin].net;
}
PAGE("first_knob") int page_first_knob(int part) {
    return nh_parts[part].first_knob;
}
PAGE("first_param") int page_first_param(int part) {
    return nh_parts[part].first_param;
}
