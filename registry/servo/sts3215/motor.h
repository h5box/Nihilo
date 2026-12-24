/* motor.h - motor and gearbox of a small servo, seen at its output shaft.
 *
 * A brush motor without inductance (it is far quicker than the shaft), its inertia, dry and
 * viscous friction, and a gearbox that keeps a share of the torque it passes on, in either
 * direction. Without that share it is model M1 of BAM (https://arxiv.org/abs/2410.08650).
 * The winding heats the case and the case the air. */
#ifndef STS_MOTOR_H
#define STS_MOTOR_H

#include <math.h>
#include <stdbool.h>

typedef struct motor_kind {
    double kt;       /* V s/rad, the same as Nm/A in front of the losses */
    double ohms;     /* at 25 C */
    double inertia;  /* kg m2, rotor and gears */
    double friction; /* Nm, dry */
    double viscous;  /* Nm s/rad */
    double loss;     /* share of the torque that stays in the gearbox */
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

/* The speed after `dt` if the shaft moves towards `way`, and that is what it does: 0 if not. Notes
 * what rubs meanwhile. */
static double moves(const motor_kind *k, motor *m, const shaft_load *l, double drive, double drag, double way,
                    double dt) {
    /* Torque that goes out costs more in front of the gearbox, what comes in brings less. */
    double share = 1 / (1 - k->loss), speed = 0;
    for (int driven = 0; driven < 2; driven++) {
        double mass = (k->inertia + share * l->inertia) / dt;
        speed = (mass * m->speed + drive + share * l->torque - way * k->friction) / (mass + drag);
        double out = l->inertia * (speed - m->speed) / dt - l->torque;
        m->dry = k->friction + fabs((share - 1) * out);
        if (way * out >= 0)
            break;
        share = 1 - k->loss;
    }
    return speed * way > 0 ? speed : 0;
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
    double drive = k->kt * volts * closed, drag = k->kt * k->kt * closed + k->viscous;
    double way = m->speed != 0 ? m->speed : drive + l->torque;
    way = way > 0 ? 1 : -1;
    m->drive = drive;
    m->viscous = drag;
    double speed = moves(k, m, l, drive, drag, way, dt);
    /* It comes to a stand on the way: then it stays there, or turns round. */
    if (speed == 0) {
        double dry = m->dry;
        speed = moves(k, m, l, drive, drag, -way, dt);
        m->dry = speed == 0 ? fmax(dry, m->dry) : m->dry;
    }
    m->speed = speed;
    m->angle += m->speed * dt;
    if (m->angle < l->low || m->angle > l->high) {
        m->angle = m->angle < l->low ? l->low : l->high;
        m->speed = 0;
    }
    m->amps = (volts - k->kt * m->speed) * closed;
    motor_heat(k, m, air, dt);
}

#endif
