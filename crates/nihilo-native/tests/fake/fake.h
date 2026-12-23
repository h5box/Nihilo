/* fake.h - what tests/fake/mod.rs writes about a design for the stand-in of the
 * circuit in circuit.c. Nodes are the nets, those of loose pins, and behind them
 * the nodes inside parts. */
#ifndef FAKE_H
#define FAKE_H

#include "nh_circuit.h"

typedef struct fake_pin {
    int part, net;
    int supply; /* node; -1: none, then high means `ideal` volts */
    double ideal;
    double drive_ohms, pull_ohms; /* 0: the pin has no such stage */
    bool input;
    double vih_ratio, vih_offset, vil_ratio, vil_offset;
} fake_pin;

typedef struct fake_part {
    int first_pin, pins;
    int first_param, params;
    int supply; /* node; -1: on from time 0 */
    double on, off;
    bool modelled;
} fake_part;

typedef enum { FAKE_RESISTOR, FAKE_SWITCH, FAKE_SUPPLY } fake_kind;

typedef struct fake_element {
    fake_kind kind;
    int a, b;  /* nodes */
    int param; /* number of its first parameter */
} fake_element;

extern const int fake_pin_count, fake_part_count, fake_element_count, fake_param_count;
extern const int fake_net_count, fake_node_count, fake_ground;
extern const fake_pin fake_pins[];
extern const fake_part fake_parts[];
extern const fake_element fake_elements[];
extern const char *const fake_net_names[];
extern const bool fake_labelled; /* statistics are labels instead of measurements */

#endif
