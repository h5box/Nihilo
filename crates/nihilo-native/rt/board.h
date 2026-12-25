/* board.h - what src/board.rs writes about the parts of one design.
 *
 * Parts are those of the Design. Pins, element parameters, stimuli, instance
 * parameters and I2C targets are numbered through all parts; a part knows its
 * first. src/number.rs counts pins, nets and element parameters. */
#ifndef NH_BOARD_H
#define NH_BOARD_H

#include "nh_cpu.h"

typedef struct nh_pin_info {
    int part, net;
    bool input; /* tells high from low */
    bool open_drain;
    bool sends; /* has an output stage */
    int supply; /* net, or -1: then high means `ideal` volts */
    double ideal;
    double drive, pull;                                /* S */
    double farads;                                     /* with its share of the trace */
    double up_ratio, up_volts, down_ratio, down_volts; /* levels, of the supply */
    const char *name;
} nh_pin_info;

/* A port that carries messages. */
typedef struct nh_talker_info {
    int part, port;
    nh_wire kind; /* NH_NO_PORT: one that a chip gives its pins to */
    int pins[4];  /* in the order of the roles, or -1 */
    double max_hertz;
} nh_talker_info;

/* What lets a direct current through from net to net, or changes that. A node is a net or, behind
 * them, lies inside a part; -1 is ground. */
typedef enum { NH_J_RESISTOR, NH_J_COIL, NH_J_SWITCH, NH_J_SUPPLY, NH_J_DIODE, NH_J_NMOS, NH_J_PMOS } nh_joint_kind;
typedef struct nh_joint_info {
    nh_joint_kind kind;
    int part;
    int at[3]; /* its terminals */
    int param, params;
} nh_joint_info;

/* An element that turns the shaft of its part. */
typedef struct nh_motor_info {
    int pin, param; /* that of the `shaft` port, and the first of the element */
} nh_motor_info;

/* A stimulus. */
typedef struct nh_knob_info {
    int part;
    bool follows; /* the ambient, until something sets it */
    int first_bind, binds;
} nh_knob_info;

/* A stimulus that is what a part of the harness shows. */
typedef struct nh_follow_info {
    int part, show; /* -1 ends the table */
    int knob;
    double low, high; /* what it may be */
} nh_follow_info;

/* A `port .. I2C` with an address. */
typedef struct nh_port_info {
    int part, port;
    int sda, scl; /* pins */
    int address;
    double max_hertz; /* 0: not stated */
} nh_port_info;

typedef struct nh_part_info {
    const char *path;
    const nh_model *model; /* NULL: circuit elements only */
    bool supplied;         /* on and off with a supply pin, else on from time 0 */
    int first_pin, pins;
    int first_param, params;
    int first_knob, knobs;
    int first_value, values;
    int first_port, ports;
    int first_talker, talkers;
    int core; /* its number in nh_chips[], or -1: no microcontroller */
} nh_part_info;

typedef struct nh_board_info {
    const char *identity; /* of the design without its values */
    int parts, pins, params, knobs, values, ports;
    int nets; /* those of loose pins included */
    int talkers, joints, nodes;
    int cores, motors;
} nh_board_info;

/* Every table ends with an entry that is not counted: C has no empty arrays. */
extern const nh_board_info nh_board;
extern const nh_part_info nh_parts[];
extern const nh_pin_info nh_pins[];
extern const nh_knob_info nh_knobs[];
extern const nh_follow_info nh_follows[];
extern const nh_port_info nh_ports[];
extern const nh_talker_info nh_talkers[];
extern const nh_joint_info nh_joints[];
extern const nh_motor_info nh_motors[];
extern const bool nh_fixed[];  /* by net: a supply or ground */
extern const bool nh_unsure[]; /* by node: what hangs on it may hold a level in a way that nothing here describes */
extern const bool nh_loaded[]; /* by node: something else than joints and pins hangs on it */
extern const int nh_chips[];   /* by core: the part it is in, in the order of the parts */
extern const int nh_binds[];   /* element parameters that move with a stimulus */

/* What the chips are flashed with, by core. In an object of its own, so that neither
 * depends on the other. */
typedef struct nh_program {
    const nh_firmware *firmware; /* NULL: nothing */
    uint32_t bytes;
} nh_program;
extern const nh_program nh_programs[];

#endif
