/* hub.h - three joints on CAN and three bus servos as one arm, for a computer that writes lines.
 *
 * It knows no pins and no clock. The board calls the hub_... functions below and offers the
 * board_... functions; tests do the same without a board.
 *
 *     here A B C        the joints 1..3 are at these degrees now: they know their place
 *     start             from off to held where it is
 *     go A B C D E F    degrees; all arrive together. "there" when they have
 *     rest              to a halt, held
 *     off               no torque; the arm falls
 *     clear             off, and what stopped it is forgotten
 *     where             the degrees of all, and the state
 *     watch MS          from now on the arm rests if no line comes for so long; 0: never
 *     do J WHAT V       an action of docs/JOINT.md at joint J, and with `set J INDEX V` and `get J INDEX`
 *                       its parameters; V is 32 bits in hexadecimal. Only while off
 *
 * Each line is answered by "ok ..." or "no: ...". When something stops the arm, "stopped: ..." comes
 * by itself. */
#ifndef HUB_H
#define HUB_H

#include "joint_group.h"
#include "sts_servo.h"

enum {
    HUB_HERTZ = 500,
    HUB_ON_CAN = 3, /* joints 1..3, their nodes */
    HUB_SERVOS = 3, /* joints 4..6, their identifiers */
    HUB_JOINTS = HUB_ON_CAN + HUB_SERVOS,
};

typedef struct {
    joint_group group;
    float patience_s; /* 0: without */
    bool stop_open, travels;
    bool lively; /* the servos may accelerate as the way asks, not as gently as the factory wants */
    joint_group_state told;

    servo_reader bus;
    uint32_t ticks;

    char line[80];
    uint8_t length;
    bool too_long;
} hub;

void hub_init(hub *h);
/* HUB_HERTZ times a second. `closed`: the line of the emergency stop, which has cut the power by itself. */
void hub_tick(hub *h, bool closed);
void hub_frame(hub *h, const joint_can_frame *in);
void hub_servo_byte(hub *h, uint8_t byte);
void hub_char(hub *h, char c);

void board_frame(const joint_can_frame *out);
void board_servos(const uint8_t *bytes, size_t n);
void board_say(const char *text);

#endif
