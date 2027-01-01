/* stepper.c - the rotor of a hybrid stepping motor with two windings.
 *
 * Each winding is an inductor and a source in the circuit of the part. The flux of the magnets in them goes with the
 * cosine and the sine of the electrical angle, the angle of the shaft times `teeth`; from that both follow, the torque
 * of a current and the voltage of a speed, with the same constant `kt`. So what the circuit loses at one is what the
 * shaft gets at the other. Angle 0 is where a current into winding A alone holds the shaft.
 *
 * Left out: iron that saturates, what it loses at high speed, warm copper, and what is uneven from step to step. */
#include "nh_math.h"
#include "nh_model.h"
#include <math.h>

#define STEP (20011 * NH_NS) /* no part of the period of a usual chopper */
#define SHORTEST (2003 * NH_NS)
#define ARC 0.1 /* electrical radians that it may turn between two looks */
#define REST (50021 * NH_NS)

typedef struct rotor {
    double volts[2];
} rotor;

static void say(nh_part *p, rotor *r, int which, int element, double volts) {
    if (volts == r->volts[which])
        return;
    r->volts[which] = volts;
    nh_tune(p, element, volts);
}

static void wake(nh_part *p, void *state) {
    rotor *r = state;
    double teeth = nh_param(p, PARAM_TEETH), kt = nh_param(p, PARAM_KT), speed = nh_speed(p, PIN_SHAFT);
    nh_time wait = STEP;
    if (fabs(speed) * teeth * STEP / NH_S > ARC)
        wait = (nh_time)fmax(ARC / (fabs(speed) * teeth) * NH_S, (double)SHORTEST);
    /* Where it will be in the middle of the time for which this holds: with the angle of now the spring between field
     * and rotor would give back more than it took, and the shaft would swing more and more. */
    double at = teeth * (nh_angle(p, PIN_SHAFT) + speed * (double)wait / NH_S / 2);
    double along = nh_cos(at), across = nh_sin(at);
    double a = nh_amps(p, ELEMENT_LA), b = nh_amps(p, ELEMENT_LB);
    nh_torque(p, PIN_SHAFT, kt * (b * along - a * across) - nh_param(p, PARAM_DETENT) * nh_sin(4 * at));
    say(p, r, 0, ELEM_EA_VOLTS, -kt * speed * across);
    say(p, r, 1, ELEM_EB_VOLTS, kt * speed * along);
    bool rests = speed == 0 && fabs(a) < 1e-4 && fabs(b) < 1e-4;
    nh_wake_at(p, nh_now(p) + (rests ? REST : wait));
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_inertia(p, PIN_SHAFT, nh_param(p, PARAM_ROTOR));
    nh_friction(p, PIN_SHAFT, nh_param(p, PARAM_DRAG), 0);
    nh_wake_at(p, nh_now(p) + 1);
}

const nh_model stepper_model = {.name = "stepper", .state_size = sizeof(rotor), .power = power, .wake = wake};
