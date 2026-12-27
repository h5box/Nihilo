/* joint_group.h - several joints on a bus as one arm, for the controller between them and the computer.
 *
 * It knows no bus and no clock; the main loop of a board does:
 *
 *     every `period_s`:       n = joint_group_tick(&g, out);  send the n frames in `out`
 *     when a frame has come:  joint_group_hear(&g, &in);
 *     when the computer says anything: joint_group_go() or joint_group_alive()
 *
 * A joint gets its place, speed and torque in every tick and answers each time. If anything goes
 * wrong, those that still can come to rest within their limits and stay there, held, until
 * joint_group_clear(). A joint on another bus, such as a servo of the wrist, can be one of them:
 * joint_group_heard(). Nothing here replaces an emergency stop made of hardware. */
#ifndef JOINT_GROUP_H
#define JOINT_GROUP_H

#include "../joint-can/joint_can.h"
#include "../motion/motion.h"

enum { JOINT_GROUP_MOST = 8 };
#define JOINT_GROUP_WAIT_S 0.1f
#define JOINT_GROUP_LATE_S 0.3f

typedef struct {
    uint8_t node;         /* 1..127; 0: not on this bus, and yours to drive by g.order */
    float low, high;      /* rad; goals outside are refused */
    motion_limits limits; /* rad/s, rad/s2, rad/s3 */
    float kp, kd;         /* Nm/rad, Nm s/rad; these and the next two only with a node */
    float torque;         /* Nm, never more */
    float inertia;        /* kg m2 that the joint speeds up: gives the torque for it ahead. 0: none */
    float astray;         /* rad between where it should be and where it is that mean: something holds it */
    /* rad. When a joint falls behind by so much at once, all stop and wait for it: whatever let it go would
     * otherwise let go a spring that `kp` winds up. For JOINT_GROUP_WAIT_S, then it counts as held. What it
     * always lags behind, as under a weight, does not count. 0: nobody waits for it. */
    float give;
    /* rad. So near to its goal it has arrived. Further off for JOINT_GROUP_LATE_S after its time, or pushed off later,
     * it counts as held. 0: only the time is looked at. */
    float arrives;
} joint_group_member;

typedef struct {
    float period_s;
    uint16_t missing; /* ticks without an answer, or without following, until a joint counts as lost */
    float patience_s; /* without a word from the computer */
    /* The joints hold each command until a frame JOINT_CAN_BEAT with its counter, for a hub with several buses:
     * package firmware/joint-buses. Each command says where the joint should be one tick later, when it is obeyed. */
    bool by_beat;
    int joints;
    joint_group_member member[JOINT_GROUP_MOST];
} joint_group_config;

typedef enum {
    JOINT_GROUP_OFF, /* the joints get no torque; their answers are heard */
    JOINT_GROUP_ON,  /* on the way to the goal, or held there */
    /* At rest or about to be, held, and takes no goals. Held as by a clutch: one that something pushes away by `give`
     * more than its load does stays where it is pushed. */
    JOINT_GROUP_STOPPED,
} joint_group_state;

/* The first one is kept, with the joint in `who`. */
typedef enum {
    JOINT_GROUP_FINE,
    JOINT_GROUP_LOST,    /* does not answer */
    JOINT_GROUP_FAILED,  /* has a fault, which stands in its answer, or does not take commands */
    JOINT_GROUP_ASTRAY,  /* is held by something, or pushed */
    JOINT_GROUP_SILENCE, /* the computer */
    JOINT_GROUP_DROPPED, /* joint_group_drop() */
} joint_group_reason;

typedef struct {
    joint_group_config config;
    int joints;
    joint_group_state state;
    joint_group_reason reason;
    int who;
    /* 0..1 of their fastest speed for what joint_group_go() begins; yours to write. 1 after joint_group_init(). */
    float pace;
    float feed[JOINT_GROUP_MOST]; /* Nm to add, such as against the weight; yours to write */
    joint_can_answer answer[JOINT_GROUP_MOST];
    motion_state now[JOINT_GROUP_MOST]; /* where they should be */
    /* What the last tick told each: to be off, or to be at a place at a speed. */
    joint_can_command order[JOINT_GROUP_MOST];

    motion_way way[JOINT_GROUP_MOST];
    uint32_t ticks, silent;
    uint16_t unheard[JOINT_GROUP_MOST], idle[JOINT_GROUP_MOST];
    uint8_t counter;
    bool held;
    /* Lost, or has let go: until all start again it gets no place to go to. If it came back after a loss of
     * its supply, it would jump there. */
    bool out[JOINT_GROUP_MOST];
    bool clearing[JOINT_GROUP_MOST];
    bool absent[JOINT_GROUP_MOST];  /* joint_group_start_some() left it out */
    uint8_t told[JOINT_GROUP_MOST]; /* the counter of its last command */
    /* Ticks that a calibration may still take to begin; CALIBRATES once it has. 0: none is asked for. */
    uint8_t calibrates[JOINT_GROUP_MOST];

    float to[JOINT_GROUP_MOST];    /* where joint_group_go() sends them */
    float usual[JOINT_GROUP_MOST]; /* rad that they lag behind, without what is sudden */
    bool goes;                     /* to `to`, and not to rest */

    /* joint_group_go_at() */
    uint16_t ahead; /* ticks until they set out; 0: there is no such goal */
    bool thinks;
    motion_work work;
    float coming[JOINT_GROUP_MOST], least;
    motion_state from[JOINT_GROUP_MOST];
    motion_limits limits[JOINT_GROUP_MOST];
    motion_way next[JOINT_GROUP_MOST];

    int waits_for; /* a joint, or -1 */
    uint32_t waited, since_start;
    bool ran[JOINT_GROUP_MOST];   /* since the start */
    bool eases[JOINT_GROUP_MOST]; /* yields as soon as it has braked */
    uint32_t since_yield[JOINT_GROUP_MOST];
    uint16_t late[JOINT_GROUP_MOST]; /* ticks that it has been beside its goal after its time */
} joint_group;

/* False, and nothing is done, if the configuration makes no sense. */
bool joint_group_init(joint_group *g, const joint_group_config *config);

/* From off, or from held after joint_group_clear(), to held where they are and ready to go. False unless every joint
 * answers, is calibrated, knows its place, is off without a fault, and is within its range. */
bool joint_group_start(joint_group *g);
/* The same with only some of them, such as one on a bench: bit 0 of `which` is the first. The others stay off, need not
 * answer, and what joint_group_go() says about them is not looked at. */
bool joint_group_start_some(joint_group *g, uint32_t which);
/* A new goal for all, at any time, also while they move. They arrive together. False if one of the goals
 * is outside the range or no number, or the group is not on: then nothing changes. */
bool joint_group_go(joint_group *g, const float *to);
/* The same, but they arrive no sooner than after `least` seconds; and how long they would need from now on. With both,
 * groups that know nothing of each other arrive together. */
bool joint_group_go_in(joint_group *g, const float *to, float least);
float joint_group_seconds(const joint_group *g, int joint, float to);
/* The same, but they set out in the tick that comes as the `ahead`th from now, 1 or more, and until then do what they
 * did. What has to be computed for that, half a millisecond for each joint on an STM32G4, is done by
 * joint_group_think() in steps of some 20 us; the tick does what is left. Only the last goal counts. */
bool joint_group_go_at(joint_group *g, const float *to, float least, uint16_t ahead);
/* False: there is nothing to compute. */
bool joint_group_think(joint_group *g);
/* To rest within the limits, and held there, ready for the next goal. Each joint for itself: the arm
 * leaves its way a little. */
void joint_group_rest(joint_group *g);
/* The computer is still there. */
void joint_group_alive(joint_group *g);
/* While off: the joint measures its motor, some 5 s, for which it has to turn freely by a turn of the rotor. Any
 * command to be off would end that, so it is only asked how it is; release, drop and clear end it. False, and `out` is
 * not to be sent, if the group is not off or the joint has no node. */
bool joint_group_calibrate(joint_group *g, int joint, uint8_t tag, joint_can_frame *out);
/* It is at it, or about to begin. */
bool joint_group_calibrating(const joint_group *g, int joint);
/* No torque any more. An arm falls. */
void joint_group_release(joint_group *g);
/* Every joint does what it does in silence, at once; `out` goes to all. */
void joint_group_drop(joint_group *g, joint_can_frame *out);
/* What stopped it is forgotten, and each joint forgets the fault that it has when it answers next. Joints that are held
 * stay held, for an arm that lets go falls: joint_group_start() then goes on from there, also with those that had let
 * go, and joint_group_release() lets go. After joint_group_drop() or a release it is off. */
void joint_group_clear(joint_group *g);

/* Stopped, cleared, and held until it starts again. */
bool joint_group_cleared(const joint_group *g);
bool joint_group_arrived(const joint_group *g);

/* The number of frames in `out`: one for every joint with a node. */
int joint_group_tick(joint_group *g, joint_can_frame *out);
/* Frames of others are none of its business. */
void joint_group_hear(joint_group *g, const joint_can_frame *in);
/* What a joint without a node has to say, as often as it says it. All that counts is state, position,
 * referenced and calibrated: JOINT_OFF, JOINT_RUNNING while it holds its place, or JOINT_FAULT. */
void joint_group_heard(joint_group *g, int joint, const joint_can_answer *a);

#endif
