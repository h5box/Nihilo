/* A car on a table. Each of its three points on the table is held by a stiff spring with a damper that slips when the
 * force gets larger than friction allows, the way in which rubber creeps before it slides. */
#include "nh_model.h"

#include <math.h>

#define G 9.80665
#define RAD (3.14159265358979323846 / 180)
#define STEP (50 * NH_US)
/* Of the springs: stiff enough that a car of a kilogram gives way by less than 0.1 mm, soft enough for the step. */
#define HERTZ 60.0
#define DAMPED 0.7
/* A point that carries nothing for so long has left the table for good: by 4 mm at 1 g. Shorter it only bounces. */
#define TIPS (30 * NH_MS)

enum { LEFT, RIGHT, SLIDER, POINTS };

typedef struct rover {
    double x, y, angle; /* m, rad: the centre of mass */
    double u, v, turn;  /* m/s to the front and to the left, rad/s */
    double bent[POINTS][2];
    double push[2];        /* N of the ground on the car in the last step, to the front and to the left */
    nh_time light[POINTS]; /* for how long it has carried nothing */
    bool fallen;
} rover;

typedef struct place {
    double x, y;
} place;

static double mm(nh_part *p, int param) {
    return nh_param(p, param) * 1e-3;
}

/* From the centre of mass, along the axes of the car. */
static place from_centre(nh_part *p, double x_mm, double y_mm) {
    return (place){(x_mm - nh_param(p, PARAM_CENTRE_X)) * 1e-3, y_mm * 1e-3};
}

static place point(nh_part *p, int which) {
    double half = nh_param(p, PARAM_TRACK) / 2;
    return which == SLIDER ? from_centre(p, nh_param(p, PARAM_SLIDER_X), 0)
                           : from_centre(p, 0, which == LEFT ? half : -half);
}

static bool on_table(nh_part *p, const rover *r, place at) {
    double c = cos(r->angle), s = sin(r->angle);
    double x = r->x + c * at.x - s * at.y, y = r->y + s * at.x + c * at.y;
    return x >= 0 && y >= 0 && x <= mm(p, PARAM_TABLE_X) && y <= mm(p, PARAM_TABLE_Y);
}

/* What each point carries: the weight, and the moment of the ground's push that far below the centre of mass. The
 * wheels share by half what is on their axle, less and more for what turns the car over sideways. */
static void carry(nh_part *p, const rover *r, double load[POINTS]) {
    double weight = nh_param(p, PARAM_MASS) * G, high = mm(p, PARAM_CENTRE_HEIGHT);
    double axle = point(p, LEFT).x, front = point(p, SLIDER).x, track = mm(p, PARAM_TRACK);
    /* Sum of load times x is - height times the push, that of load times y - height times the one to the left. */
    load[SLIDER] = (-high * r->push[0] - weight * axle) / (front - axle);
    double wheels = weight - load[SLIDER], over = high * r->push[1] / track;
    load[LEFT] = wheels / 2 - over;
    load[RIGHT] = wheels / 2 + over;
}

static double eye(nh_part *p, const rover *r, int x, int y) {
    bool seen = !r->fallen && on_table(p, r, from_centre(p, nh_param(p, x), nh_param(p, y)));
    return mm(p, seen ? PARAM_EYE_HEIGHT : PARAM_FAR);
}

static void show(nh_part *p, const rover *r, double ahead, double aside, double spin) {
    place imu = from_centre(p, nh_param(p, PARAM_IMU_X), nh_param(p, PARAM_IMU_Y));
    double squared = r->turn * r->turn;
    nh_show(p, SHOW_TURNING, r->turn / RAD);
    nh_show(p, SHOW_ACCEL_X, (ahead - spin * imu.y - squared * imu.x) / G);
    nh_show(p, SHOW_ACCEL_Y, (aside + spin * imu.x - squared * imu.y) / G);
    nh_show(p, SHOW_SPEED, r->u);
    nh_show(p, SHOW_EYE1, eye(p, r, PARAM_EYE1_X, PARAM_EYE1_Y));
    nh_show(p, SHOW_EYE2, eye(p, r, PARAM_EYE2_X, PARAM_EYE2_Y));
}

static void stand_still(nh_part *p, rover *r) {
    r->u = r->v = r->turn = 0;
    nh_torque(p, PIN_LEFT, 0);
    nh_torque(p, PIN_RIGHT, 0);
    show(p, r, 0, 0, 0);
}

/* The force of a point against sliding at `ahead` and `aside`, at most `most`. */
static void hold(double bent[2], double ahead, double aside, double stiff, double damp, double most, double force[2]) {
    double dt = (double)STEP / (double)NH_S, slides[2] = {ahead, aside};
    for (int i = 0; i < 2; i++) {
        bent[i] += slides[i] * dt;
        force[i] = -stiff * bent[i] - damp * slides[i];
    }
    double size = hypot(force[0], force[1]);
    if (size > most) {
        for (int i = 0; i < 2; i++) {
            force[i] *= most / size;
            bent[i] = -force[i] / stiff;
        }
    }
}

static void wake(nh_part *p, void *state) {
    rover *r = state;
    static const char *const NAMES[POINTS] = {"its left wheel", "its right wheel", "what slides below it"};
    static const int WHEELS[2] = {PIN_LEFT, PIN_RIGHT};
    /* Seen from outside, the right wheel goes ahead when it turns like the hands of a clock. */
    static const double AHEAD[2] = {1, -1};
    if (r->fallen) {
        return;
    }
    double dt = (double)STEP / (double)NH_S, mass = nh_param(p, PARAM_MASS), radius = mm(p, PARAM_RADIUS);
    double load[POINTS], push[2] = {0, 0}, spin = 0;
    carry(p, r, load);
    /* The lightest that any of the springs meets is a third of the car. */
    double rate = 2 * 180 * RAD * HERTZ, stiff = mass / 3 * rate * rate, damp = 2 * DAMPED * mass / 3 * rate;
    for (int i = 0; i < POINTS; i++) {
        place at = point(p, i);
        r->light[i] = load[i] > 0 ? 0 : r->light[i] + STEP;
        load[i] = fmax(load[i], 0);
        if (r->light[i] > TIPS) {
            nh_fault(p, "%s leaves the table: the car tips over", NAMES[i]);
            r->fallen = true;
        } else if (!on_table(p, r, at)) {
            nh_fault(p, "%s is over the edge of the table: the car falls", NAMES[i]);
            r->fallen = true;
        }
        if (r->fallen) {
            stand_still(p, r);
            return;
        }
        double ahead = r->u - r->turn * at.y, aside = r->v + r->turn * at.x, force[2];
        if (i != SLIDER) {
            ahead -= AHEAD[i] * nh_speed(p, WHEELS[i]) * radius;
        }
        double friction = i == SLIDER ? nh_param(p, PARAM_SLIDER_FRICTION) : nh_stimulus(p, STIM_FRICTION);
        hold(r->bent[i], ahead, aside, stiff, damp, friction * load[i], force);
        if (i != SLIDER) {
            nh_torque(p, WHEELS[i], -AHEAD[i] * force[0] * radius);
        }
        push[0] += force[0];
        push[1] += force[1];
        spin += at.x * force[1] - at.y * force[0];
    }
    spin /= nh_param(p, PARAM_INERTIA);
    double ahead = push[0] / mass, aside = (push[1] + nh_stimulus(p, STIM_PUSHED)) / mass;
    show(p, r, ahead, aside, spin);
    /* The axes turn with the car. */
    double u = r->u + dt * (ahead + r->turn * r->v), v = r->v + dt * (aside - r->turn * r->u);
    r->u = u;
    r->v = v;
    r->turn += dt * spin;
    r->angle += dt * r->turn;
    r->x += dt * (cos(r->angle) * u - sin(r->angle) * v);
    r->y += dt * (sin(r->angle) * u + cos(r->angle) * v);
    r->push[0] = push[0];
    r->push[1] = push[1];
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    rover *r = state;
    if (!on) {
        return;
    }
    r->angle = nh_param(p, PARAM_HEADING) * RAD;
    double forward = mm(p, PARAM_CENTRE_X);
    r->x = mm(p, PARAM_X) + cos(r->angle) * forward;
    r->y = mm(p, PARAM_Y) + sin(r->angle) * forward;
    nh_inertia(p, PIN_LEFT, nh_param(p, PARAM_WHEEL_INERTIA));
    nh_inertia(p, PIN_RIGHT, nh_param(p, PARAM_WHEEL_INERTIA));
    show(p, r, 0, 0, 0);
    nh_wake_at(p, nh_now(p) + STEP);
}

const nh_model rover_on_table = {.name = "rover_on_table", .state_size = sizeof(rover), .power = power, .wake = wake};
