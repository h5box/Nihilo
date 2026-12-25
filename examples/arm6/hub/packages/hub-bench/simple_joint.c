/* A joint as the hub sees it: answers each command, moves as it is told, lets go when it hears nothing. What it says
 * about itself on the console: "at 12.3" in degrees when it comes to rest, "lets go". */
#include "nh_model.h"

/* A model is one file: with it comes the very code with which a real joint reads and writes its frames. */
#include "firmware/joint-can/joint_can.c"

#include <math.h>
#include <stdio.h>

/* docs/JOINT.md: the states and faults that matter here. */
enum { OFF = 0, RUNNING = 1, FAULT = 3 };
enum { SILENCE = 9, STOPPED = 10 };

#define TICK NH_MS
#define INERTIA 0.1
#define PATIENCE (100 * NH_MS)
#define DEGREES (180 / 3.14159265358979323846)

typedef struct {
    joint_can_command c;
    double position, speed, torque;
    nh_time heard;
    uint8_t state, fault, counter;
    bool alive, referenced, moved;
    uint16_t still; /* ms */
} joint;

static uint32_t period(double hertz) {
    return (uint32_t)(1e12 / hertz + 0.5);
}

static void say(nh_part *p, const char *text) {
    while (*text)
        nh_console(p, (uint8_t)*text++);
}

static void send(nh_part *p, const joint_can_frame *f) {
    nh_msg m = {.bit_ps = period(nh_param(p, PARAM_RATE)), .flags = NH_FD, .id = f->id, .length = f->length};
    m.fast_ps = period(nh_param(p, PARAM_FAST));
    for (int i = 0; i < f->length; i++)
        m.data[i] = f->data[i];
    if (nh_can_send(p, PORT_BUS))
        nh_send(p, PORT_BUS, &m);
}

static void answer(nh_part *p, const joint *j) {
    joint_can_frame f;
    joint_can_put_answer(&f, (uint8_t)nh_param(p, PARAM_NODE),
                         &(joint_can_answer){
                             .state = j->state,
                             .counter = j->counter,
                             .fault = j->fault,
                             .position = (float)j->position,
                             .speed = (float)j->speed,
                             .torque = (float)j->torque,
                             .bus = (float)nh_volts(p, PIN_VM),
                             .winding = 25,
                             .board = 25,
                             .referenced = j->referenced,
                             .calibrated = true,
                         });
    send(p, &f);
}

static void fail(nh_part *p, joint *j, uint8_t why) {
    if (j->state != RUNNING)
        return;
    j->state = FAULT;
    j->fault = why;
    say(p, "lets go\n");
    answer(p, j);
}

/* With the supply come and go the memory and the place; the wheel stays where it is. */
static void look(nh_part *p, joint *j) {
    const bool alive = nh_level(p, PIN_VM);
    if (alive != j->alive) {
        *j = (joint){.alive = alive, .position = j->position, .speed = j->speed, .heard = nh_now(p)};
        nh_msg as = {
            .bit_ps = period(nh_param(p, PARAM_RATE)), .fast_ps = period(nh_param(p, PARAM_FAST)), .flags = NH_FD};
        nh_listen(p, PORT_BUS, alive ? &as : NULL);
    }
    if (j->alive && !nh_level(p, PIN_STOP))
        fail(p, j, STOPPED);
}

static void power(nh_part *p, void *state, bool on) {
    joint *j = state;
    if (!on)
        return;
    nh_drive(p, PIN_TX, NH_HIGH);
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 0, true);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 0, true);
    nh_listen(p, PORT_BUS, NULL);
    look(p, j);
    nh_wake_at(p, nh_now(p) + TICK);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)high;
    if (pin == PIN_VM || pin == PIN_STOP)
        look(p, state);
}

static void wake(nh_part *p, void *state) {
    joint *j = state;
    const double dt = (double)TICK * 1e-12;
    nh_wake_at(p, nh_now(p) + TICK);
    if (j->alive && nh_now(p) - j->heard > PATIENCE)
        fail(p, j, SILENCE);
    j->torque = 0;
    if (j->state == RUNNING) {
        j->torque = j->c.kp * (j->c.position - j->position) + j->c.kd * (j->c.speed - j->speed) + j->c.torque;
        j->torque = fmin(fmax(j->torque, -j->c.limit), j->c.limit);
    }
    const double falls = j->state == RUNNING ? nh_param(p, PARAM_WEIGHT) * sin(j->position) : 0;
    /* A little friction, so that it stops when it is let go. */
    j->speed = (j->speed + (j->torque + falls) / INERTIA * dt) / (1 + 2 / INERTIA * dt * (j->state != RUNNING));
    if (nh_stimulus(p, STIM_HELD) >= 0.5)
        j->speed = 0;
    j->position += j->speed * dt;
    const bool moves = fabs(j->speed) > 0.01;
    j->moved |= moves;
    j->still = (uint16_t)(moves ? 0 : j->still < 100 ? j->still + 1 : 100);
    if (j->moved && j->still == 50) {
        char text[32];
        j->moved = false;
        snprintf(text, sizeof text, "at %.1f\n", j->position * DEGREES);
        say(p, text);
    }
}

static void request(nh_part *p, joint *j, const joint_can_frame *f) {
    joint_can_frame out = {.id = (uint16_t)(JOINT_CAN_REPLY + nh_param(p, PARAM_NODE)), .length = 8};
    for (int i = 0; i < 8; i++)
        out.data[i] = f->data[i];
    const int index = f->data[2] | f->data[3] << 8;
    uint32_t bits = 0, why = 0;
    for (int i = 0; i < 4; i++)
        bits |= (uint32_t)f->data[4 + i] << 8 * i;
    if (f->data[0] != JOINT_CAN_DO || (index != JOINT_CAN_CLEAR && index != JOINT_CAN_REFERENCE))
        why = JOINT_CAN_UNKNOWN;
    else if (j->state == RUNNING || (index == JOINT_CAN_CLEAR && !nh_level(p, PIN_STOP)))
        why = JOINT_CAN_NOT_NOW;
    else if (index == JOINT_CAN_CLEAR)
        j->state = OFF, j->fault = 0;
    else
        j->position = joint_can_number(bits), j->referenced = true;
    if (why) {
        out.data[0] |= JOINT_CAN_REFUSED;
        for (int i = 0; i < 4; i++)
            out.data[4 + i] = (uint8_t)(why >> 8 * i);
    }
    send(p, &out);
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    joint *j = state;
    const int node = (int)nh_param(p, PARAM_NODE);
    (void)port;
    if (!j->alive || (m->flags & (NH_BAD | NH_EXTENDED | NH_REMOTE)))
        return;
    joint_can_frame f = {.id = (uint16_t)m->id, .length = m->length};
    for (int i = 0; i < m->length; i++)
        f.data[i] = m->data[i];
    if (f.id == JOINT_CAN_STOP || f.id == JOINT_CAN_STOP + node) {
        fail(p, j, STOPPED);
    } else if (f.id == JOINT_CAN_REQUEST + node && f.length == 8) {
        request(p, j, &f);
    } else if (f.id == JOINT_CAN_COMMAND + node) {
        joint_can_command c;
        if (!joint_can_get_command(&f, &c))
            return;
        if (c.counter != j->counter || j->state == OFF)
            j->heard = nh_now(p);
        j->counter = c.counter;
        j->c = c;
        if (j->state != FAULT)
            j->state = c.kind == JOINT_CAN_MOVE && j->referenced ? RUNNING : OFF;
        answer(p, j);
    }
}

const nh_model simple_joint = {
    .name = "simple joint",
    .state_size = sizeof(joint),
    .power = power,
    .wake = wake,
    .edge = edge,
    .heard = heard,
};
