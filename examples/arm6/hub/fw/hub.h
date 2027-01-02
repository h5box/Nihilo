/* hub.h - three joints on CAN and three bus servos as one arm, for a computer that writes lines.
 *
 * It knows no pins and no clock. The board calls the hub_... functions below and offers the
 * board_... functions; tests do the same without a board.
 *
 *     here A B C        the joints 1..3 are at these degrees now: they know their place
 *     start             from off to held where it is
 *     start J K ...     only these joints; the others stay off and need not be there
 *     go A B C D E F    degrees; all arrive together. "there" when they have
 *     speed P           percent of the fastest speed, for each `go` from now on; 10 after power-up
 *     rest              to a halt, held
 *     off               no torque; the arm falls
 *     clear             what stopped it is forgotten. An arm that is held stays held, until `start` or `off`
 *     where             the degrees of all, and the state; `?` for one that is silent or does not know its place
 *     power             the voltages of the supply, behind the switch and at the servos
 *     watch MS          from now on the arm rests if no line comes for so long; 0: never
 *     do J WHAT V       an action of docs/JOINT.md at joint J, and with `set J INDEX V` and `get J INDEX`
 *                       its parameters; V is 32 bits in hexadecimal. Only while off. `do J 2 0` calibrates, some 5 s,
 *                       then "calibration: joint J is done" comes, or "... has not finished"; `off` ends it
 *
 *     servo N           4..6: the only servo that is plugged in gets this number and keeps it. Only while off
 *     middle J          4..6: where servo J stands now is its 0, and it keeps that. Only while off
 *
 * Each line is answered by "ok ..." or "no: ...", also when the joint that it is for says nothing. When something stops
 * the arm, "stopped: ..." comes by itself; while it is not on, the button says "stop: pressed", and in any state
 * "stop: released".
 *
 * After power-up nobody gets a supply before the button has been pressed and let go once: so it is known to work. */
#ifndef HUB_H
#define HUB_H

#include "arm_weight.h"
#include "joint_group.h"
#include "rail.h"
#include "sts_servo.h"

enum {
    HUB_HERTZ = 500,
    HUB_ON_CAN = 3, /* joints 1..3, their nodes */
    HUB_SERVOS = 3, /* joints 4..6, their identifiers */
    HUB_JOINTS = HUB_ON_CAN + HUB_SERVOS,
};

typedef struct hub_step hub_step;

typedef struct {
    joint_group group;
    float patience_s; /* 0: without */
    bool stop_open, travels;
    uint8_t closed_for;  /* ticks that the line has been closed since power-up */
    bool opened, proven; /* after that it has opened, and closed again */
    rail rail;
    rail_state rail_told;
    rail_sight seen;
    int32_t servos_mv;
    uint8_t servos_low;        /* ticks that their supply has been too low */
    bool servos_shorted;       /* until `clear` */
    uint8_t waits[HUB_ON_CAN]; /* ticks that a request may still wait for its answer */
    bool lively;               /* the servos may accelerate as the way asks, not as gently as the factory wants */
    joint_group_state told;
    bool calibrates[HUB_ON_CAN];
    bool gives_up; /* a calibration that ends now has been ended by a line */

    servo_reader bus;
    /* What a line has asked of one servo. Meanwhile nobody else speaks on their wire. */
    struct {
        const hub_step *step; /* the next one; NULL: nothing */
        uint8_t number;       /* its own, after the first step also if it is new */
        uint8_t found;        /* who answered the question to everybody */
        uint8_t answers, wait;
        bool right; /* it says what it was told */
    } chore;
    uint32_t ticks;

    char line[80];
    uint8_t length;
    bool too_long;
} hub;

/* The links of the arm that the hub sits on, from the turret to the hand. */
extern const arm_link HUB_LINKS[HUB_JOINTS];

void hub_init(hub *h);
/* HUB_HERTZ times a second. The line of the emergency stop has cut the power by itself when it opens. Returns whether
 * the switch of the power shall be closed. */
bool hub_tick(hub *h, const rail_sight *see);
/* Whether the converter for the servos shall work. */
bool hub_feeds_servos(const hub *h);
void hub_frame(hub *h, const joint_can_frame *in);
void hub_servo_byte(hub *h, uint8_t byte);
void hub_char(hub *h, char c);

void board_frame(const joint_can_frame *out);
void board_servos(const uint8_t *bytes, size_t n);
void board_say(const char *text);

#endif
