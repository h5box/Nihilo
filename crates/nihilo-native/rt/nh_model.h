/* nh_model.h - what a behavioural model of a part is written against.
 *
 * A model is one C11 file inside a package. It defines one `const nh_model`,
 * named in the package by `behavior "file.c" { symbol .. }`, and talks to the
 * rest of the device only through the callbacks and services declared here.
 *
 * Rules every model keeps:
 *
 *  - All state lives in the block passed to each callback. No globals, no heap,
 *    no pointers inside the state (not even into itself): the runtime takes
 *    snapshots by copying bytes and may continue a copy elsewhere.
 *  - Simulated time stands still inside a callback.
 *  - The same inputs give the same outputs. No clocks, no I/O, no rand().
 *  - A device misused by its circuit or firmware says so with nh_fault().
 *
 * The compiler puts names of the part in front of the model: PIN_<name>,
 * PORT_<name>, STIM_<name>, PARAM_<name> and ELEM_<element>_<param>, all upper
 * case with every character that C does not allow in names turned into `_`.
 */
#ifndef NH_MODEL_H
#define NH_MODEL_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* Picoseconds since the start of the simulation. */
typedef uint64_t nh_time;
#define NH_NEVER UINT64_MAX
#define NH_NS ((nh_time)1000)
#define NH_US (1000 * NH_NS)
#define NH_MS (1000 * NH_US)
#define NH_S (1000 * NH_MS)

/* One placed part of one simulated device. Opaque. */
typedef struct nh_part nh_part;

typedef enum { NH_Z, NH_LOW, NH_HIGH } nh_out;

typedef struct nh_frame {
    uint16_t width, height;
    bool rgb;        /* 3 bytes per pixel instead of 1 grey byte */
    uint8_t *pixels; /* rows top to bottom; room for NH_FRAME_BYTES */
} nh_frame;
#define NH_FRAME_BYTES (320 * 240 * 3)

typedef struct nh_model {
    const char *name;
    /* Bytes of state. Zeroed before every power-up. */
    size_t state_size;

    /* The supply rose above the `on` voltage, or fell below `off`. While off, a
     * model gets no other callback, drives nothing and draws nothing. A part
     * without a supply is switched on once, at time 0. */
    void (*power)(nh_part *p, void *state, bool on);

    /* The time given to nh_wake_at() has come. */
    void (*wake)(nh_part *p, void *state);

    /* The input cell of a digital pin changed its mind. Thresholds and
     * hysteresis come from the pin definition. After power-up the first call
     * reports each pin that starts high. */
    void (*edge)(nh_part *p, void *state, int pin, bool high);

    /* Someone turned a knob: a scenario, an attack, a person at the viewer. */
    void (*stimulus)(nh_part *p, void *state, int index, double value);

    /* I2C target. The runtime decodes the wires bit by bit for every `port ..
     * I2C` of the part, matches the address and drives SDA; the model deals in
     * bytes. The return value of start and write is the acknowledge. */
    bool (*i2c_start)(nh_part *p, void *state, int port, bool read);
    bool (*i2c_write)(nh_part *p, void *state, int port, uint8_t byte);
    uint8_t (*i2c_read)(nh_part *p, void *state, int port);
    void (*i2c_stop)(nh_part *p, void *state, int port);

    /* The outside world types into a terminal. */
    void (*console)(nh_part *p, void *state, uint8_t byte);

    /* What a person would see on this display now. */
    void (*frame)(nh_part *p, const void *state, nh_frame *out);
} nh_model;

/* ---------------------------------------------------------------- services */

nh_time nh_now(const nh_part *p);

/* Ask for one wake() at time t. A new call replaces the earlier one; NH_NEVER
 * cancels. A time that is not in the future means: as soon as this callback
 * has returned. */
void nh_wake_at(nh_part *p, nh_time t);

/* Output stage of a digital pin, with the pin's own drive resistance to its
 * supply or to ground. An open-drain pin ignores NH_HIGH. */
void nh_drive(nh_part *p, int pin, nh_out out);
/* Internal pull resistor: NH_HIGH pulls up, NH_LOW pulls down. */
void nh_pull(nh_part *p, int pin, nh_out pull);

/* Logic level at the input cell, and the true voltage against ground. */
bool nh_level(nh_part *p, int pin);
double nh_volts(nh_part *p, int pin);

/* Current this part draws from a supply pin to its ground, until changed. */
void nh_load(nh_part *p, int pin, double amps);

/* Current value of a knob, an instance parameter, or the air temperature. A
 * stimulus called `temperature` follows the ambient until something sets it. */
double nh_stimulus(nh_part *p, int index);
double nh_param(nh_part *p, int index);
double nh_ambient(nh_part *p);

/* Change a parameter of one of this part's own circuit elements, e.g. close a
 * switch: nh_tune(p, ELEM_SW_CLOSED, 1). */
void nh_tune(nh_part *p, int param, double value);

/* A terminal shows one received byte to the outside world. */
void nh_console(nh_part *p, uint8_t byte);

/* Log lines. A fault is something the real part would not forgive, such as a
 * command sequence the datasheet forbids; it fails the scenario. The same
 * fault from the same place is reported once. */
void nh_note(nh_part *p, const char *format, ...) __attribute__((format(printf, 2, 3)));
void nh_fault(nh_part *p, const char *format, ...) __attribute__((format(printf, 2, 3)));

#endif
