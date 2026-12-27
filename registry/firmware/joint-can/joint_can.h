/* joint_can.h - what a joint and whoever commands it say to each other on CAN FD. The same
 * file serves both ends and needs nothing else; docs/JOINT.md describes the bytes.
 *
 * Standard identifiers, data at the higher bit rate. All numbers little-endian. */
#ifndef JOINT_CAN_H
#define JOINT_CAN_H

#include <stdbool.h>
#include <stdint.h>

#define JOINT_CAN_VERSION 1
#define JOINT_CAN_NODES 127 /* 1..127; 0 means all of them */

/* Identifier = kind + node. The lower one wins the bus. */
enum {
    JOINT_CAN_STOP = 0x000,    /* no data: every node it reaches lets go as after silence */
    JOINT_CAN_BEAT = 0x080,    /* to all: the moves that wait for it count from now on. No node, no answer */
    JOINT_CAN_COMMAND = 0x100, /* to a node, answered at once */
    JOINT_CAN_ANSWER = 0x180,  /* from it; also unasked when a fault comes */
    JOINT_CAN_REQUEST = 0x200, /* parameters and actions */
    JOINT_CAN_REPLY = 0x280,
};

typedef struct {
    uint16_t id;
    uint8_t length;
    uint8_t data[64];
} joint_can_frame;

/* A held move is answered at once and obeyed with the next beat, by all joints of all buses at the same moment. One
 * that a joint has when a beat with another counter comes is thrown away: it is of another time. */
enum { JOINT_CAN_OFF, JOINT_CAN_MOVE, JOINT_CAN_HELD };

/* 16 bytes. torque = kp (position - p) + kd (speed - v) + torque, within +-limit. In steps of
 * 1 urad, 0.01 rad/s, 0.01 Nm, 0.1 Nm/rad, 0.01 Nm s/rad. */
typedef struct {
    uint8_t kind;
    uint8_t counter; /* 0..15, another one in each command: the same one again counts as silence */
    float position, speed, torque, limit, kp, kd;
} joint_can_command;

/* 16 bytes. */
typedef struct {
    uint8_t state;   /* joint_state */
    uint8_t counter; /* of the command that it answers */
    uint8_t fault;   /* joint_fault */
    float position, speed, torque;
    float bus;             /* V, in steps of 10 mV */
    int8_t winding, board; /* C */
    bool referenced, calibrated;
    bool warm;    /* gives less than its full current */
    bool refused; /* the last command */
} joint_can_answer;

/* A request of 8 bytes: operation, tag, index (16 bits), value (32 bits). The reply begins alike;
 * the highest bit of the operation is set where it was refused, and the value says why. */
enum {
    JOINT_CAN_READ = 1,
    JOINT_CAN_WRITE = 2,
    JOINT_CAN_DESCRIBE = 3, /* reply of 48 bytes: type, writable, 2 of 0, lowest, highest, unit (8), name (24) */
    JOINT_CAN_DO = 4,       /* index: one of the actions */
    JOINT_CAN_REFUSED = 0x80,
};
enum { JOINT_CAN_NUMBER, JOINT_CAN_WHOLE }; /* types: float of 32 bits, unsigned integer */
enum {
    JOINT_CAN_CLEAR = 1,     /* a fault */
    JOINT_CAN_CALIBRATE = 2, /* the rotor has to be free */
    JOINT_CAN_REFERENCE = 3, /* value: position, right within half a turn of the rotor */
    JOINT_CAN_ZERO_HERE = 4, /* the joint is at 0 now; asks for a save */
    JOINT_CAN_SAVE = 5,
    JOINT_CAN_RESTORE = 6, /* the calibration that was written counts, and is saved */
};
enum {
    JOINT_CAN_UNKNOWN = 1, /* no such operation, parameter or action */
    JOINT_CAN_READ_ONLY = 2,
    JOINT_CAN_RANGE = 3,   /* also: does not fit to the other parameters */
    JOINT_CAN_NOT_NOW = 4, /* only while off, only in a fault */
};

/* What does not fit into its steps is taken to the end of the range. */
void joint_can_put_command(joint_can_frame *f, uint8_t node, const joint_can_command *c);
/* False for a frame of another length, version or kind. */
bool joint_can_get_command(const joint_can_frame *f, joint_can_command *c);
/* For the held moves with this counter. */
void joint_can_put_beat(joint_can_frame *f, uint8_t counter);
bool joint_can_get_beat(const joint_can_frame *f, uint8_t *counter);
void joint_can_put_answer(joint_can_frame *f, uint8_t node, const joint_can_answer *a);
bool joint_can_get_answer(const joint_can_frame *f, joint_can_answer *a);
void joint_can_put_request(joint_can_frame *f, uint8_t node, uint8_t operation, uint8_t tag, uint16_t index,
                           uint32_t value);

uint32_t joint_can_bits(float x);
float joint_can_number(uint32_t bits);

#endif
