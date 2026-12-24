/* motor.h - motor and gearbox of a small servo, seen at its output shaft.
 *
 * A brush motor without inductance (it is far quicker than the shaft), its inertia, and friction
 * that depends on the speed and on what presses on the gears from either side: model M6 of BAM
 * (https://arxiv.org/abs/2410.08650). The winding heats the case and the case the air. */
#ifndef STS_MOTOR_H
#define STS_MOTOR_H

#include <math.h>
#include <stdbool.h>

typedef struct motor_kind {
    double kt;      /* V s/rad, the same as Nm/A in front of the losses */
    double ohms;    /* at 25 C */
    double inertia; /* kg m2, rotor and gears */
    double viscous; /* Nm s/rad */
    /* Dry friction, Nm: always, for each Nm of the motor and for each Nm of the load; and what
     * comes on top while the shaft stands or turns slower than `slow`, rad/s. */
    double friction, by_motor, by_load;
    double still, still_by_motor, still_by_load; /* the same */
    double still_by_motor2, still_by_load2;      /* 1/Nm */
    double slow, steep;
    double gear; /* for the power 1.5 of the motor's torque: see the package */
} motor_kind;

typedef struct motor {
    double angle, speed;  /* rad, rad/s */
    double amps;          /* in the winding */
    double winding, body; /* C */
    /* What the last step was made of: the torque of the winding, and what rubs, which only slows down. */
    double drive;   /* Nm, in front of the losses */
    double dry;     /* Nm, with what the gearbox keeps */
    double viscous; /* Nm s/rad, with what the winding brakes by itself */
} motor;

/* What hangs on the shaft. */
typedef struct shaft_load {
    double torque;    /* Nm, helps where it has the sign of the speed */
    double inertia;   /* kg m2 */
    double low, high; /* rad, where it runs against a stop */
} shaft_load;

typedef enum { BRIDGE_OPEN, BRIDGE_DRIVES } bridge;

/* Copper. */
#define PER_KELVIN 0.00393

/* Estimates: 55 g, some 4 g of them winding and rotor, 72 cm2 of surface in still air. */
#define WINDING_JOULES 2.0 /* per K */
#define BODY_JOULES 45.0
#define WINDING_OHMS 6.0 /* K/W, winding to case */
#define BODY_OHMS 14.0   /* K/W, case to air */

static double motor_ohms(const motor_kind *k, const motor *m) {
    return k->ohms * (1 + PER_KELVIN * (m->winding - 25));
}

/* What dry friction holds at most: `motor` and `load` are the torques from both sides, positive in the same direction.
 */
static double motor_friction(const motor_kind *k, double motor, double load, double speed) {
    double most = k->friction + fabs(load * k->by_load - motor * k->by_motor) + k->gear * pow(fabs(motor), 1.5);
    double still = k->still + fabs(load * k->still_by_load - motor * k->still_by_motor);
    if (motor * load < 0)
        still += fabs(load) < fabs(motor) ? k->still_by_load2 * load * load : k->still_by_motor2 * motor * motor;
    return most + still * exp(-pow(fabs(speed) / k->slow, k->steep));
}

static void motor_heat(const motor_kind *k, motor *m, double air, double dt) {
    double flows = (m->winding - m->body) / WINDING_OHMS;
    m->winding += (m->amps * m->amps * motor_ohms(k, m) - flows) * dt / WINDING_JOULES;
    m->body += (flows - (m->body - air) / BODY_OHMS) * dt / BODY_JOULES;
}

/* Goes on by `dt`, at most some milliseconds, with `volts` on the average at the winding. */
static void motor_step(const motor_kind *k, motor *m, const shaft_load *l, bridge b, double volts, double air,
                       double dt) {
    double ohms = motor_ohms(k, m), closed = b == BRIDGE_DRIVES ? 1 / ohms : 0;
    double drive = k->kt * volts * closed, brake = k->kt * k->kt * closed;
    double dry = motor_friction(k, drive - brake * m->speed, l->torque, m->speed);
    m->drive = drive;
    m->dry = dry;
    m->viscous = brake + k->viscous;
    /* What would turn it without the friction, which only takes away. */
    double mass = (k->inertia + l->inertia) / dt, push = mass * m->speed + drive + l->torque;
    m->speed = fabs(push) <= dry ? 0 : copysign(fabs(push) - dry, push) / (mass + brake + k->viscous);
    m->angle += m->speed * dt;
    if (m->angle < l->low || m->angle > l->high) {
        m->angle = m->angle < l->low ? l->low : l->high;
        m->speed = 0;
    }
    m->amps = (volts - k->kt * m->speed) * closed;
    motor_heat(k, m, air, dt);
}

#endif
