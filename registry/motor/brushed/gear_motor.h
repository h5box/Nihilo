/* gear_motor.h - a motor with brushes and its gear.
 *
 * The winding is a circuit element, which also turns the shaft. Here are the weight of the rotor, the gear and the
 * encoder.
 *
 * The gear loses the same share of whatever goes through it, in both directions, and that is friction on the shaft: of
 * the torque of the motor when the motor drives, of the load when that does.
 *
 * Left out: warm copper, which has more resistance; the angle that a gear can move before its teeth touch; the bars of
 * the commutator; wear. */
#include "nh_math.h"
#include "nh_model.h"
#include <math.h>

#define TURN 6.283185307179586
#define STEP (10007 * NH_NS) /* no part of the period of a usual bridge */
#define REST (50021 * NH_NS)
#define SMOOTH 1e-4 /* s, over which the current is taken for the torque: far less than a rotor needs to follow */
/* The gear bears the most for a moment. How long that is nobody says: an estimate. */
#define MOMENT (100 * NH_MS)

typedef struct gear_motor {
    double amps;
    nh_time stepped, beyond;
    bool told;
    int at;
} gear_motor;

static void show(nh_part *p, gear_motor *m, double turns) {
#ifdef PIN_VCC
    int at = (int)floor(turns * nh_param(p, PARAM_EDGES)) & 3;
    bool on = nh_volts(p, PIN_VCC) >= 3.5;
    if (at == m->at && on)
        return;
    m->at = on ? at : -1;
    /* Which way round it is for which turn, the datasheet leaves open: here A is first when the shaft turns as M1 above
     * M2 makes it turn. */
    nh_drive(p, PIN_A, !on ? NH_Z : at == 1 || at == 2 ? NH_HIGH : NH_LOW);
    nh_drive(p, PIN_B, !on ? NH_Z : at >= 2 ? NH_HIGH : NH_LOW);
#else
    (void)p, (void)m, (void)turns;
#endif
}

/* Until an edge of the encoder is due. */
static nh_time edge_due(nh_part *p, double turns, double speed) {
#ifdef PIN_VCC
    double edges = nh_param(p, PARAM_EDGES), place = turns * edges, rate = fabs(speed) / TURN * edges;
    double left = speed > 0 ? floor(place) + 1 - place : place - floor(place);
    if (rate > 0 && left / rate < 1e-3)
        return (nh_time)(left / rate * NH_S) + 1;
#else
    (void)p, (void)turns, (void)speed;
#endif
    return NH_NEVER;
}

static void wake(nh_part *p, void *state) {
    gear_motor *m = state;
    double seconds = (double)(nh_now(p) - m->stepped) / NH_S;
    double gear = nh_param(p, PARAM_GEAR), most = nh_param(p, PARAM_MOST);
    double lost = 1 - nh_param(p, PARAM_PASSES), speed = nh_speed(p, PIN_SHAFT), angle = nh_angle(p, PIN_SHAFT);
    m->stepped = nh_now(p);

    double amps = nh_amps(p, ELEMENT_TURNS), before = m->amps;
    m->amps += (amps - m->amps) * (1 - nh_exp(-seconds / SMOOTH));
    double torque = nh_param(p, PARAM_KT) * m->amps, load = fabs(nh_on_shaft(p, PIN_SHAFT).torque);
    /* Whoever runs into a stop pushes with any force for a moment: the gear feels no more than breaks it. */
    double through = fmax(fabs(torque), fmin(load, 2 * most));
    nh_friction(p, PIN_SHAFT, nh_param(p, PARAM_DRAG) + lost * through, nh_param(p, PARAM_DRAG_SPEED));
    double out = fmax(fabs(torque) * (1 - lost), fmin(load, 2 * most));
    if (out <= most)
        m->beyond = nh_now(p) + MOMENT;
    if (nh_now(p) >= m->beyond && !m->told) {
        m->told = true;
        nh_fault(p, "%.1f Nm go through its gear for 100 ms, which bears %.2f Nm for a moment", out, most);
    }

    show(p, m, angle / TURN * gear);
    bool rests = speed == 0 && fabs(m->amps - before) < 1e-4 && fabs(amps - m->amps) < 1e-3;
    nh_time next = rests ? REST : STEP, edge = edge_due(p, angle / TURN * gear, speed * gear);
    if (edge < next)
        next = edge;
    nh_wake_at(p, nh_now(p) + next);
}

static void power(nh_part *p, void *state, bool on) {
    gear_motor *m = state;
    if (!on)
        return;
    double gear = nh_param(p, PARAM_GEAR);
    m->at = -1;
    m->beyond = nh_now(p) + MOMENT;
    m->stepped = nh_now(p);
    nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_ROTOR) * gear * gear);
    nh_friction(p, PIN_SHAFT, nh_param(p, PARAM_DRAG), nh_param(p, PARAM_DRAG_SPEED));
#ifdef PIN_VCC
    nh_load(p, PIN_VCC, 10e-3); /* "a maximum of 10 mA" */
#endif
    nh_wake_at(p, nh_now(p) + 1);
}

const nh_model gear_motor_model = {
    .name = "gear motor", .state_size = sizeof(gear_motor), .power = power, .wake = wake};
