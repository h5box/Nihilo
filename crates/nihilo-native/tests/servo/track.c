/* The servo moves a pendulum. Reads one line
 *     kt ohms inertia viscous friction by_motor by_load still still_by_motor still_by_load still_by_motor2
 * still_by_load2 slow steep gear gain speed volts mass arm_mass length start acceleration in SI units and radians, the
 * last one as register 85 has it, then goals in rad, one for each millisecond, and prints the angle of the shaft at the
 * beginning of each. */
#include <stdio.h>

#include "sts.h"

int main(void) {
    sts_kind k = {.volts_max = 20};
    motor_kind *m = &k.motor;
    double volts, mass, arm, length, start, goal;
    int acceleration;
    double *const numbers[] = {
        &m->kt,
        &m->ohms,
        &m->inertia,
        &m->viscous,
        &m->friction,
        &m->by_motor,
        &m->by_load,
        &m->still,
        &m->still_by_motor,
        &m->still_by_load,
        &m->still_by_motor2,
        &m->still_by_load2,
        &m->slow,
        &m->steep,
        &m->gear,
        &k.gain,
        &k.full_speed,
        &volts,
        &mass,
        &arm,
        &length,
        &start,
    };
    for (size_t i = 0; i < sizeof numbers / sizeof *numbers; i++)
        if (scanf("%lf", numbers[i]) != 1)
            return 1;
    if (scanf("%d", &acceleration) != 1)
        return 1;
    sts s = {.m = {.angle = start}};
    sts_start(&s, &k, 25);
    s.reg[STS_TORQUE] = 1;
    s.reg[STS_MAX_ACCELERATION] = (uint8_t)acceleration;
    s.reg[STS_MIN_FORCE] = s.reg[STS_DEAD_UP] = s.reg[STS_DEAD_DOWN] = 0;
    while (scanf("%lf", &goal) == 1) {
        printf("%.9f\n", s.m.angle);
        shaft_load l = {.low = -1e6, .high = 1e6};
        l.inertia = (mass + arm / 3) * length * length;
        l.torque = -(mass + arm / 2) * 9.80665 * length * sin(s.m.angle);
        s.goal = goal;
        s.m.winding = 25;
        sts_tick(&s, &k, volts, &l, 25);
    }
    return 0;
}
