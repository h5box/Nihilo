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
} nh_pin_info;

/* A stimulus. */
typedef struct nh_knob_info {
    int part;
    bool follows; /* the ambient, until something sets it */
    int first_bind, binds;
} nh_knob_info;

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
} nh_part_info;

typedef struct nh_board_info {
    const char *identity; /* of the design without its values */
    int parts, pins, params, knobs, values, ports;
    int nets; /* those of loose pins included */
    int mcu;  /* a part, or -1 */
} nh_board_info;

/* Every table ends with an entry that is not counted: C has no empty arrays. */
extern const nh_board_info nh_board;
extern const nh_part_info nh_parts[];
extern const nh_pin_info nh_pins[];
extern const nh_knob_info nh_knobs[];
extern const nh_port_info nh_ports[];
extern const int nh_binds[]; /* element parameters that move with a stimulus */

/* What the chip is flashed with. In an object of its own, so that neither
 * depends on the other. */
extern const nh_firmware *const nh_program; /* NULL: nothing */
extern const uint32_t nh_program_bytes;

#endif
