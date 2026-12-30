/* A joint of a few numbers on its bus: rt/nh_watched.h behind the very code with which a real joint reads and writes
 * its frames. */
#include "nh_model.h"
#include "nh_watched.c"

#include "firmware/joint-can/joint_can.c"

/* docs/JOINT.md: the states and faults that matter here. */
enum { OFF = 0, RUNNING = 1, FAULT = 3 };
enum { SILENCE = 9, STOPPED = 10 };
#define ON_VOLTS 9.8
#define OFF_VOLTS 9.0
enum { WRITTEN = 100 }; /* parameters have smaller numbers */

#define TICK (NH_MS / 2) /* a step of the bodies */

typedef struct {
    nh_watched_state pushes;
    joint_can_command now, held;
    double offset; /* rad: where the joint is while its shaft is at 0 */
    double angle, speed;
    nh_time heard;
    nh_time brakes; /* when its brake is back */
    uint32_t written[WRITTEN];
    bool known[WRITTEN];
    uint8_t state, fault, counter;
    bool alive, referenced, holds, fresh;
} joint;

static uint32_t period(double hertz) {
    return (uint32_t)(1e12 / hertz + 0.5);
}

static double ratio(nh_part *p) {
    const double by = nh_param(p, PARAM_RATIO);
    return nh_stimulus(p, STIM_REVERSED) >= 0.5 ? -by : by;
}

static nh_watched numbers(nh_part *p) {
    return (nh_watched){
        .delay = nh_param(p, PARAM_DELAY),
        .parts = nh_param(p, PARAM_PARTS),
        .wakes = nh_param(p, PARAM_WAKES),
        .shorted = nh_param(p, PARAM_SHORTED),
        .most = nh_param(p, PARAM_MOST),
        .able = nh_param(p, PARAM_ABLE),
        .warm = nh_param(p, PARAM_WARM),
        .hot = nh_param(p, PARAM_HOT),
        .fast = nh_stimulus(p, STIM_FASTEST),
        .low = nh_param(p, PARAM_LOW),
        .drops = nh_param(p, PARAM_DROPS),
        .patience = nh_param(p, PARAM_PATIENCE),
        .damping = nh_param(p, PARAM_DAMPING),
        .rest = nh_param(p, PARAM_REST),
        .idle = nh_param(p, PARAM_IDLE),
        .ohms = nh_param(p, PARAM_OHMS),
        .housing = nh_param(p, PARAM_HOUSING),
        .holds = nh_param(p, PARAM_HOLDS),
        .winding = nh_param(p, PARAM_WINDING),
        .follows = nh_param(p, PARAM_FOLLOWS),
    };
}

static void send(nh_part *p, const joint_can_frame *f) {
    nh_msg m = {.bit_ps = period(nh_param(p, PARAM_RATE)), .flags = NH_FD, .id = f->id, .length = f->length};
    m.fast_ps = period(nh_param(p, PARAM_FAST));
    for (int i = 0; i < f->length; i++)
        m.data[i] = f->data[i];
    if (nh_can_send(p, PORT_BUS))
        nh_send(p, PORT_BUS, &m);
}

static int8_t degrees(double x) {
    return (int8_t)(x > 127 ? 127 : x);
}

static void answer(nh_part *p, const joint *j) {
    joint_can_frame f;
    const double body = nh_param(p, PARAM_AIR) + j->pushes.body;
    joint_can_put_answer(&f, (uint8_t)nh_stimulus(p, STIM_NODE),
                         &(joint_can_answer){
                             .state = j->state,
                             .counter = j->counter,
                             .fault = j->fault,
                             .position = (float)(j->angle + j->offset),
                             .speed = (float)j->speed,
                             .torque = (float)j->pushes.torque,
                             .bus = (float)nh_volts(p, PIN_VM),
                             .winding = degrees(body + j->pushes.copper),
                             .board = degrees(nh_param(p, PARAM_AIR)),
                             .referenced = j->referenced,
                             .calibrated = true,
                             .warm = body + j->pushes.copper > nh_param(p, PARAM_WARM),
                         });
    send(p, &f);
}

/* Its brake holds it again, though not at once if it was open; only the heat stays. */
static void lets_go(nh_part *p, joint *j) {
    if (j->pushes.awake >= nh_param(p, PARAM_PARTS))
        j->brakes = nh_now(p) + (nh_time)(nh_param(p, PARAM_DROPS) * 1e12);
    j->pushes = (nh_watched_state){.body = j->pushes.body, .copper = j->pushes.copper};
    j->fresh = j->holds = false;
}

static void fail(nh_part *p, joint *j, uint8_t why) {
    if (j->state != RUNNING)
        return;
    j->state = FAULT;
    j->fault = why;
    /* It damps after silence, and the line of the stop closes the brake. */
    if (why == STOPPED)
        lets_go(p, j);
    answer(p, j);
}

/* With the supply come and go the memory and the place. */
static void look(nh_part *p, joint *j) {
    const bool alive = nh_volts(p, PIN_VM) > (j->alive ? OFF_VOLTS : ON_VOLTS);
    if (alive != j->alive) {
        const nh_watched_state was = {.body = j->pushes.body, .copper = j->pushes.copper};
        *j = (joint){.alive = alive, .pushes = was, .heard = nh_now(p), .angle = j->angle, .speed = j->speed};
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
    const double by = nh_param(p, PARAM_RATIO);
    nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_INERTIA));
    nh_friction(p, PIN_SHAFT, nh_param(p, PARAM_DRY) / by, nh_param(p, PARAM_VISCOUS) / (by * by));
    nh_drive(p, PIN_TX, NH_HIGH);
    nh_pass(p, PORT_INSIDE, PORT_WIRES, 0, true);
    nh_pass(p, PORT_WIRES, PORT_INSIDE, 0, true);
    nh_listen(p, PORT_BUS, NULL);
    look(p, j);
    nh_wake_at(p, nh_now(p) + TICK);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)high;
    if (pin == PIN_STOP)
        look(p, state);
}

static void wake(nh_part *p, void *state) {
    joint *j = state;
    const nh_watched w = numbers(p);
    const double by = ratio(p), volts = nh_volts(p, PIN_VM);
    nh_wake_at(p, nh_now(p) + TICK);
    look(p, j);
    j->angle = nh_angle(p, PIN_SHAFT) / by;
    j->speed = nh_speed(p, PIN_SHAFT) / by;
    const bool pushes = j->alive && (j->state == RUNNING || (j->state == FAULT && j->fault == SILENCE));
    if (pushes) {
        const joint_can_command *c = &j->now;
        const nh_order o = {c->position - j->offset, c->speed, c->torque, c->limit, c->kp, c->kd};
        nh_watched_step(&w, &j->pushes, j->fresh ? &o : NULL, j->angle, j->speed, volts, nh_param(p, PARAM_AIR),
                        TICK * 1e-12);
        j->fresh = false;
        if (j->state == RUNNING && (double)(nh_now(p) - j->heard) * 1e-12 > w.patience)
            fail(p, j, SILENCE);
    } else {
        j->pushes.torque = nh_now(p) < j->brakes ? 0 : -w.shorted * j->speed;
        j->pushes.amps = j->alive && volts > 1 ? w.rest / volts : 0;
    }
    nh_torque(p, PIN_SHAFT, j->pushes.torque / by);
    nh_load(p, PIN_VM, j->pushes.amps);
}

/* 0: done, else why not. */
static uint32_t does(nh_part *p, joint *j, int action, uint32_t bits) {
    if (action == JOINT_CAN_CALIBRATE || action < JOINT_CAN_CLEAR || action > JOINT_CAN_RESTORE)
        return JOINT_CAN_UNKNOWN;
    if (j->state == RUNNING || (action == JOINT_CAN_CLEAR && !nh_level(p, PIN_STOP)))
        return JOINT_CAN_NOT_NOW;
    if (action == JOINT_CAN_CLEAR) {
        j->state = OFF, j->fault = 0;
        lets_go(p, j);
    } else if (action == JOINT_CAN_REFERENCE || action == JOINT_CAN_ZERO_HERE) {
        j->offset = (action == JOINT_CAN_REFERENCE ? joint_can_number(bits) : 0) - j->angle;
        j->referenced = true;
    }
    return 0;
}

/* Parameters are kept and mean nothing here. */
static void request(nh_part *p, joint *j, const joint_can_frame *f) {
    joint_can_frame out = {.id = (uint16_t)(JOINT_CAN_REPLY + nh_stimulus(p, STIM_NODE)), .length = 8};
    for (int i = 0; i < 8; i++)
        out.data[i] = f->data[i];
    const int index = f->data[2] | f->data[3] << 8;
    uint32_t bits = 0, why = 0;
    for (int i = 0; i < 4; i++)
        bits |= (uint32_t)f->data[4 + i] << 8 * i;
    if (f->data[0] == JOINT_CAN_DO) {
        why = does(p, j, index, bits);
    } else if (index >= WRITTEN || (f->data[0] != JOINT_CAN_WRITE && f->data[0] != JOINT_CAN_READ)) {
        why = JOINT_CAN_UNKNOWN;
    } else if (f->data[0] == JOINT_CAN_READ) {
        why = j->known[index] ? 0 : JOINT_CAN_UNKNOWN;
        bits = j->written[index];
    } else if (j->state != OFF) {
        why = JOINT_CAN_NOT_NOW;
    } else {
        j->written[index] = bits;
        j->known[index] = true;
    }
    if (why)
        out.data[0] |= JOINT_CAN_REFUSED;
    for (int i = 0; i < 4; i++)
        out.data[4 + i] = (uint8_t)((why ? why : bits) >> 8 * i);
    send(p, &out);
}

static void obeys(nh_part *p, joint *j, const joint_can_command *c) {
    if (j->state == FAULT)
        return;
    const bool runs = c->kind != JOINT_CAN_OFF && j->referenced;
    if (!runs && j->state == RUNNING)
        lets_go(p, j);
    j->state = runs ? RUNNING : OFF;
    j->now = *c;
    j->fresh = runs;
}

static void heard(nh_part *p, void *state, int port, const nh_msg *m) {
    joint *j = state;
    const int node = (int)nh_stimulus(p, STIM_NODE);
    (void)port;
    if (!j->alive || (m->flags & (NH_BAD | NH_EXTENDED | NH_REMOTE)))
        return;
    joint_can_frame f = {.id = (uint16_t)m->id, .length = m->length};
    for (int i = 0; i < m->length; i++)
        f.data[i] = m->data[i];
    joint_can_command c;
    uint8_t beat;
    if (f.id == JOINT_CAN_STOP || f.id == JOINT_CAN_STOP + node) {
        fail(p, j, STOPPED);
    } else if (f.id == JOINT_CAN_REQUEST + node && f.length == 8) {
        request(p, j, &f);
    } else if (f.id == JOINT_CAN_BEAT && joint_can_get_beat(&f, &beat)) {
        if (j->holds && j->held.counter == beat)
            obeys(p, j, &j->held);
        j->holds = false;
    } else if (f.id == JOINT_CAN_COMMAND + node && joint_can_get_command(&f, &c)) {
        /* The same counter again is silence. */
        if (c.counter != j->counter || j->state == OFF) {
            j->heard = nh_now(p);
            if (c.kind == JOINT_CAN_HELD)
                j->held = c, j->holds = true;
            else
                obeys(p, j, &c);
        }
        j->counter = c.counter;
        answer(p, j);
    }
}

const nh_model watched_joint = {
    .name = "watched joint",
    .state_size = sizeof(joint),
    .power = power,
    .wake = wake,
    .edge = edge,
    .heard = heard,
};
