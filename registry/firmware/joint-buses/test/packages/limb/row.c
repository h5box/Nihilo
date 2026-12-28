/* Eight joints that are where they are told to be, on one cable. A joint that runs and gets nothing new for a beat is a
 * mistake of the hub, and said. */
#include "nh_model.h"

/* A model is one file: with it comes the very code with which a real joint reads and writes its frames. */
#include "firmware/joint-can/joint_can.c"

/* docs/JOINT.md: the states and faults that matter here. */
enum { JOINTS = 8, OFF = 0, RUNNING = 1, FAULT = 3, SILENCE = 9, STOPPED = 10 };
#define PATIENCE (20 * NH_MS)
#define PULSE (20 * NH_US)
/* No joint goes on with its last speed for longer than some beats. */
#define GOES_ON (5 * NH_MS)

typedef struct {
    joint_can_command c, held;
    nh_time obeyed;
    double position;
    uint8_t state, fault, counter;
    bool holds;
} joint;

typedef struct {
    joint joints[JOINTS];
    unsigned asks; /* joints that have to answer */
    bool moved, cut;
    nh_time low; /* when the pulses end, or NH_NEVER */
} row;

static double seconds(nh_time t) {
    return (double)t / (double)NH_S;
}

static double place(nh_part *p, const joint *j) {
    nh_time since = nh_now(p) - j->obeyed;
    since = since > GOES_ON ? GOES_ON : since;
    return j->state == RUNNING ? (double)j->c.position + (double)j->c.speed * seconds(since) : j->position;
}

static nh_msg rates(nh_part *p) {
    return (nh_msg){.bit_ps = (uint32_t)(1e12 / nh_param(p, PARAM_RATE) + 0.5),
                    .fast_ps = (uint32_t)(1e12 / nh_param(p, PARAM_FAST) + 0.5),
                    .flags = NH_FD};
}

static void talk(nh_part *p, row *r) {
    while (r->asks && !r->cut && nh_can_send(p, PORT_BUS)) {
        const int i = __builtin_ctz(r->asks);
        const joint *j = &r->joints[i];
        const joint_can_answer a = {.state = j->state,
                                    .counter = j->counter,
                                    .fault = j->fault,
                                    .position = (float)place(p, j),
                                    .speed = j->state == RUNNING ? j->c.speed : 0,
                                    .bus = 48,
                                    .winding = 25,
                                    .board = 25,
                                    .referenced = true,
                                    .calibrated = true};
        joint_can_frame f;
        nh_msg m = rates(p);
        joint_can_put_answer(&f, (uint8_t)(i + 1), &a);
        m.id = f.id;
        m.length = f.length;
        for (int k = 0; k < f.length; k++)
            m.data[k] = f.data[k];
        r->asks &= r->asks - 1;
        nh_send(p, PORT_BUS, &m);
    }
}

static void lets_go(nh_part *p, joint *j, uint8_t why) {
    j->position = place(p, j);
    j->holds = false;
    if (j->state == RUNNING) {
        j->state = FAULT;
        j->fault = why;
    }
}

static void plan(nh_part *p, const row *r) {
    nh_time next = r->low;
    for (int i = 0; i < JOINTS; i++)
        if (r->joints[i].state == RUNNING && r->joints[i].obeyed + PATIENCE < next)
            next = r->joints[i].obeyed + PATIENCE;
    nh_wake_at(p, next);
}

static void obey(nh_part *p, joint *j, const joint_can_command *c) {
    j->c = *c;
    j->state = RUNNING;
    j->obeyed = nh_now(p);
}

static void beat(nh_part *p, row *r, uint8_t counter) {
    bool any = false, moves = false;
    for (int i = 0; i < JOINTS; i++) {
        joint *j = &r->joints[i];
        const bool told = j->holds && j->counter == counter;
        j->holds = false;
        if (told && j->state != FAULT) {
            obey(p, j, &j->held);
            any = true;
        } else if (j->state == RUNNING) {
            nh_fault(p, "joint %d was told nothing for a beat", i + 1);
        }
        moves |= j->state == RUNNING && j->c.speed != 0;
    }
    if (any)
        nh_drive(p, PIN_OBEYS, NH_HIGH);
    if (r->moved && !moves)
        nh_drive(p, PIN_RESTS, NH_HIGH);
    r->moved = moves;
    r->low = nh_now(p) + PULSE;
}

static void power(nh_part *p, void *state, bool on) {
    row *r = state;
    if (!on)
        return;
    for (int i = 0; i < JOINTS; i++)
        r->joints[i].position = 0;
    r->low = NH_NEVER;
    const nh_msg as = rates(p);
    nh_drive(p, PIN_TX, NH_HIGH);
    nh_drive(p, PIN_OBEYS, NH_LOW);
    nh_drive(p, PIN_RESTS, NH_LOW);
    nh_listen(p, PORT_BUS, &as);
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 0, true);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 0, true);
}

static void wake(nh_part *p, void *state) {
    row *r = state;
    if (nh_now(p) >= r->low) {
        nh_drive(p, PIN_OBEYS, NH_LOW);
        nh_drive(p, PIN_RESTS, NH_LOW);
        r->low = NH_NEVER;
    }
    for (int i = 0; i < JOINTS; i++)
        if (r->joints[i].state == RUNNING && nh_now(p) >= r->joints[i].obeyed + PATIENCE)
            lets_go(p, &r->joints[i], SILENCE);
    plan(p, r);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    row *r = state;
    const nh_msg as = rates(p);
    (void)index;
    r->cut = value >= 0.5;
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 0, !r->cut);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 0, !r->cut);
    nh_listen(p, PORT_BUS, r->cut ? NULL : &as);
    r->asks = 0;
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    row *r = state;
    uint8_t counter;
    (void)port;
    if (r->cut || (m->flags & (NH_BAD | NH_EXTENDED | NH_REMOTE)))
        return;
    joint_can_frame f = {.id = (uint16_t)m->id, .length = m->length};
    for (int i = 0; i < m->length; i++)
        f.data[i] = m->data[i];
    if (joint_can_get_beat(&f, &counter))
        beat(p, r, counter);
    for (int i = 0; i < JOINTS; i++) {
        joint *j = &r->joints[i];
        joint_can_command c;
        if (f.id == JOINT_CAN_STOP || f.id == JOINT_CAN_STOP + i + 1) {
            lets_go(p, j, STOPPED);
        } else if (f.id == JOINT_CAN_REQUEST + i + 1 && f.length == 8 && f.data[0] == JOINT_CAN_DO &&
                   f.data[2] == JOINT_CAN_CLEAR) {
            if (j->state == FAULT)
                j->state = OFF, j->fault = 0;
        } else if (f.id == JOINT_CAN_COMMAND + i + 1 && joint_can_get_command(&f, &c)) {
            const bool fresh = c.counter != j->counter;
            j->counter = c.counter;
            j->holds = fresh && c.kind == JOINT_CAN_HELD;
            j->held = c;
            if (c.kind == JOINT_CAN_MOVE && fresh && j->state != FAULT)
                obey(p, j, &c);
            if (c.kind == JOINT_CAN_OFF && j->state == RUNNING)
                j->position = place(p, j), j->state = OFF;
            r->asks |= 1u << i;
        }
    }
    talk(p, r);
    plan(p, r);
}

static void sent(nh_part *p, void *state, int port, const nh_msg *m, bool good) {
    (void)port, (void)m, (void)good;
    talk(p, state);
}

const nh_model joint_row = {
    .name = "eight joints",
    .state_size = sizeof(row),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
    .heard = heard,
    .sent = sent,
};
