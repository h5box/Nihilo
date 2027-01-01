/* joint_node.h - a joint as a node on the bus: takes frames, gives frames, and keeps what has to
 * survive without a supply. It knows neither the controller nor the flash of a chip; the main
 * loop of a board does:
 *
 *     while a frame has come:  hold off the interrupt of joint_step();
 *                              answer = joint_node_hear(&node, &in, &out);
 *                              let it come again;  send `out` if there is an answer
 *     joint_node_speaks():     the same way, some hundred times a second
 *     if (node.save):          write joint_node_store() to flash, then node.save = false */
#ifndef JOINT_NODE_H
#define JOINT_NODE_H

#include "../foc/joint.h"
#include "joint_can.h"
#include <stddef.h>

/* What is kept in flash. Whole words, so that it can be written as it is. */
typedef struct {
    uint32_t mark;
    uint32_t used; /* of the settings */
    uint32_t settings[32];
    uint32_t zero_turn;
    joint_calibration motor;
    uint32_t check;
} joint_stored;

typedef struct {
    joint *joint;
    joint_config made;  /* what the firmware was built with */
    uint32_t number;    /* of the node, 1..127 */
    uint32_t zero_turn; /* what the encoder says where the joint is at 0 */
    /* The gear hides which turn the rotor is in. A joint that always wakes up in the same place
     * can be told so once: with `wakes_at_rest` it takes `rest` as its reference. */
    uint32_t wakes_at_rest;
    float rest;
    /* An encoder behind the gear sees that turn: `output` of the configuration, joint_node_output(). What it says where
     * the joint is at 0, in turns, or -1 as long as nobody has said so. */
    float output_zero;
    uint32_t output_turn;          /* its last reading */
    uint8_t steady, blind, astray; /* readings in a row: in order, none, somewhere else */
    joint_calibration given;       /* written over the bus, not in use before JOINT_CAN_RESTORE */
    bool save;                     /* somebody wants joint_node_store() in flash */
    uint32_t saved, unsaved;       /* how often that went well, and how often not: main() counts */
    uint8_t counter;
    bool heard, refused, told, rested, calibrating;
    joint_command held; /* a move that waits for the beat with the number `counter` */
    bool holds;
    /* For a board whose joint brakes while it is off: `called` with each command to move and each wish to calibrate,
     * for the board to take back, and `moves` until the next word to let go. */
    bool called, moves;
    /* It watches how fast the joint sinks: ohms of one phase of the shorted motor at the last release, 0 before one
     * that tells, and whether it once fell instead. That stays until somebody writes a 0. */
    float brake_ohms;
    uint32_t brake_weak;
} joint_node;

/* Sets up the joint as well. `stored` may be anything that lies in flash: it is taken if it is whole
 * and its values make sense with this firmware; otherwise the joint is as it was built, without
 * calibration. Says which. */
bool joint_node_init(joint_node *n, joint *j, const joint_config *config, uint8_t number, const joint_stored *stored);
/* True if `out` is to be sent. */
bool joint_node_hear(joint_node *n, const joint_can_frame *in, joint_can_frame *out);
/* Whether that frame asks this joint, which is off, to calibrate: that takes an awake board. It counts as a call. */
bool joint_node_calibrates(joint_node *n, const joint_can_frame *in);
/* What an encoder behind the gear says, a hundred times a second: a fraction of a turn of the joint. Once it knows
 * where the joint is at 0, a joint that wakes up takes its reference from it, without moving. It is a fault, and the
 * reference is lost, if it says nothing for ten times or another place than the encoder on the rotor for three: a
 * quarter of a turn of the rotor or more apart. So gear and encoder together may be wrong by that much, 6 degrees of
 * the joint at 15:1. */
void joint_node_output(joint_node *n, bool ok, uint32_t turn);
/* What has to be said unasked: a new fault, once. Also takes the reference after waking up. */
bool joint_node_speaks(joint_node *n, joint_can_frame *out);
void joint_node_store(const joint_node *n, joint_stored *out);

#endif
