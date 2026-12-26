/* The car as one body on a plane: it rolls along its own axis and turns about the middle of its axle, driven by what
 * the tyres pass on. All in SI units and rad; x points where the car looks at the start, y to its left. */
#include <math.h>
#include <stdio.h>

#include "nh_model.h"

#define PI 3.14159265358979323846

static const double gravity = 9.81;
/* The weight lies 11 mm behind the axle: two wheels carry most of it, the rear skid the rest; plastic on wood. */
static const double on_wheels = 0.69, skid_friction = 0.25;
/* Of the body about the upright axis, kg m2: two motors of 31 g and two wheels of 35 g at 57 mm, board and cell. */
static const double yaw_inertia = 6.5e-4;
static const double wheel_inertia = 2.5e-5;
/* With one wheel over the edge the car leans until its board lies on it: 16 mm below, 65 mm from the middle. */
static const double lean = 0.24;
/* The program gives angles in degrees. */
#define RAD (3.14159265358979323846 / 180)

typedef struct {
    double x, y, yaw, speed, turning;
    double rest_x, rest_y, rest_yaw; /* where it last stood */
    double still, path;              /* s, m */
    double told[5];                  /* to the eyes and the gyro: only news is told */
    int stops;
    double pace;    /* s to the next look */
    double push[2]; /* N m of the tyres, as the shafts know it */
    double bent[2]; /* m by which the tyres are bent where they touch */
    bool moving, fallen, hangs, scolded;
    int pinched;    /* 1 the left wheel, -1 the right one */
    double pressed; /* s for which the held wheel has been driven */
} desk;

static void say(nh_part *p, const char *text) {
    for (; *text; text++)
        nh_console(p, (uint8_t)*text);
}

static double within(double value, double most) {
    return value > most ? most : value < -most ? -most : value;
}

/* From a point of the car to the nearest edge of the table, positive on it. */
static double inside(nh_part *p, const desk *d, double ex, double ey) {
    double x = d->x + ex * cos(d->yaw) - ey * sin(d->yaw), y = d->y + ex * sin(d->yaw) + ey * cos(d->yaw);
    double least = nh_stimulus(p, STIM_AHEAD) - x;
    least = fmin(least, x + nh_stimulus(p, STIM_BEHIND));
    return fmin(least, fmin(nh_stimulus(p, STIM_ASIDE) - y, 1 + y));
}

static bool news(double *told, double value, double least) {
    if (fabs(value - *told) < least)
        return false;
    *told = value;
    return true;
}

static void tell(nh_part *p, desk *d, bool held) {
    const double ex = nh_param(p, PARAM_EYES_X), ey = nh_param(p, PARAM_EYES_Y);
    const int pin[4] = {PIN_FL, PIN_FR, PIN_RL, PIN_RR};
    const double at[4][2] = {{ex, ey}, {ex, -ey}, {-ex, ey}, {-ex, -ey}};
    for (int i = 0; i < 4; i++) {
        /* The spot that a sensor sees is some 6 mm wide. */
        double share = held ? 0 : inside(p, d, at[i][0], at[i][1]) / 6e-3 + 0.5;
        share = share < 0 ? 0 : share > 1 ? 1 : share;
        const double light = 1 + share * nh_stimulus(p, STIM_BRIGHT);
        if (news(&d->told[i], light, 1e-3))
            nh_inertia(p, pin[i], light);
    }
    if (news(&d->told[4], d->turning, 1e-4))
        nh_torque(p, PIN_BODY, d->turning); /* a step of the gyro is 3e-4 rad/s */
    /* Level it never stands: it leans back on the rear skid. Hanging it leans to the side as well. */
    const double back = cos(nh_stimulus(p, STIM_BACK) * RAD);
    nh_inertia(p, PIN_BODY, 2 + (held ? cos(nh_stimulus(p, STIM_TILT) * RAD) : d->hangs ? cos(lean) * back : back));
}

/* What a person with a ruler sees when the car has come to rest. */
static void judge(nh_part *p, desk *d) {
    char text[120];
    double dx = d->x - d->rest_x, dy = d->y - d->rest_y;
    double along = 1e3 * (dx * cos(d->rest_yaw) + dy * sin(d->rest_yaw));
    double degrees = (d->yaw - d->rest_yaw) * 180 / PI;
    d->stops++;
    if (fabs(degrees) >= 45)
        snprintf(text, sizeof text, "%s %s: %.2f deg%s\n", degrees > 0 ? "left" : "right",
                 fabs(fabs(degrees) - 90) <= 2 ? "90 deg kept" : "TURN MISSED", degrees,
                 fabs(fabs(degrees) - 90) <= 0.6 ? ", to 0.6 deg" : "");
    else if (fabs(along) >= 60)
        snprintf(text, sizeof text, "%s %s: %.1f mm, %.2f deg\n", along > 0 ? "forward" : "back",
                 fabs(fabs(along) - 100) <= 5 ? "10 cm kept" : "STEP MISSED", along, degrees);
    else
        snprintf(text, sizeof text, "moved %.1f mm, %.2f deg\n", along, degrees);
    say(p, text);
    double edge = fmin(nh_stimulus(p, STIM_AHEAD) - d->x, d->x + nh_stimulus(p, STIM_BEHIND));
    snprintf(text, sizeof text, "stop %d at %.1f mm, %.1f mm, %.2f deg, edge %.0f mm from the axle\n", d->stops,
             1e3 * d->x, 1e3 * d->y, d->yaw * 180 / PI, 1e3 * edge);
    say(p, text);
    double away = 1e3 * hypot(d->x, d->y), round = remainder(d->yaw, 2 * PI) * 180 / PI;
    if (d->path > 0.35 && away <= 20 && fabs(round) <= 5) {
        snprintf(text, sizeof text, "home within 2 cm: %.1f mm, %.2f deg\n", away, round);
        say(p, text);
    }
    d->rest_x = d->x;
    d->rest_y = d->y;
    d->rest_yaw = d->yaw;
}

static void push(nh_part *p, desk *d, double left, double right) {
    if (news(&d->push[0], left, 2e-5))
        nh_torque(p, PIN_LEFT, left);
    if (news(&d->push[1], right, 2e-5))
        nh_torque(p, PIN_RIGHT, right);
}

/* Every millisecond while something moves, every 3 ms while all is at rest. */
static void wake(nh_part *p, void *state) {
    desk *d = state;
    const double dt = d->pace;
    /* On a table where the car turns by less the tyres act as if they were further apart. */
    const double half = nh_param(p, PARAM_TRACK) / 2 / nh_stimulus(p, STIM_TURNS), mass = nh_param(p, PARAM_KILOS);
    const double r = nh_stimulus(p, STIM_WHEEL) / 2;
    const bool held = nh_stimulus(p, STIM_HELD) >= 0.5;
    const double wl = nh_speed(p, PIN_LEFT), wr = nh_speed(p, PIN_RIGHT);
    const double finger = nh_stimulus(p, STIM_PINCH);
    const int pinched = finger >= 0.5 ? 1 : finger <= -0.5 ? -1 : 0;
    d->pace = !held && (d->moving || fabs(wl) > 0.02 || fabs(wr) > 0.02) ? 1e-3 : 3e-3;
    nh_wake_at(p, nh_now(p) + (d->pace > 2e-3 ? 3 : 1) * NH_MS);

    if (pinched != d->pinched) {
        d->pinched = pinched;
        nh_friction(p, PIN_LEFT, pinched > 0 ? 2.0 : 0, 1e-5);
        nh_friction(p, PIN_RIGHT, pinched < 0 ? 2.0 : 0, 1e-5);
    }
    /* What the motor puts on the shaft while fingers hold it. 5 mN m are far below what turns a wheel. */
    if (pinched && fabs(nh_on_shaft(p, pinched > 0 ? PIN_LEFT : PIN_RIGHT).torque) > 5e-3)
        d->pressed += dt;
    else {
        if (d->pressed > 0.02) {
            char text[60];
            snprintf(text, sizeof text, "held wheel was driven for %.2f s\n", d->pressed);
            say(p, text);
        }
        d->pressed = 0;
    }
    if (d->pressed > 0.5 && !d->scolded) {
        d->scolded = true;
        say(p, "PUSHED A HELD WHEEL FOR HALF A SECOND\n");
        nh_fault(p, "a motor has pushed for half a second against the fingers that hold its wheel");
    }
    if (held) {
        push(p, d, 0, 0);
        d->bent[0] = d->bent[1] = 0;
        d->speed = d->turning = 0;
        tell(p, d, true);
        return;
    }
    /* A hand turns it: the gyro feels that, and what a ruler says begins anew. */
    double spin = nh_stimulus(p, STIM_SPIN) * PI / 180;
    if (spin != 0) {
        d->bent[0] = d->bent[1] = 0;
        d->yaw += spin * dt;
        d->turning = spin;
        d->speed = 0;
        tell(p, d, false);
        d->turning = 0;
        d->rest_yaw = d->yaw;
        d->moving = false;
        return;
    }
    /* Each tyre is a stiff spring with a damper, as stiff as a step of a millisecond allows, that slides when it is
     * pulled harder than it grips. */
    double most = nh_stimulus(p, STIM_GRIP) * on_wheels * mass * gravity / 2;
    double wheel = (nh_on_shaft(p, PIN_LEFT).inertia + wheel_inertia) / (r * r);
    double all = 1 / (1 / wheel + 1 / mass + half * half / yaw_inertia), damper = 0.6 * all / dt,
           spring = 0.15 * all / (dt * dt);
    double rolls = 1 - nh_stimulus(p, STIM_CREEP), force[2];
    for (int i = 0; i < 2; i++) {
        const double slides = r * (i ? wr : wl) * rolls - (d->speed + (i ? 1 : -1) * d->turning * half);
        d->bent[i] += slides * dt;
        force[i] = within(damper * slides + spring * d->bent[i], most);
        if (fabs(force[i]) >= most)
            d->bent[i] = force[i] / spring;
    }
    double left = force[0], right = force[1];
    const double beside = nh_param(p, PARAM_TRACK) / 2;
    const double edge_left = inside(p, d, 0, beside), edge_right = inside(p, d, 0, -beside);
    if (edge_left < 0)
        left = 0;
    if (edge_right < 0)
        right = 0;
    push(p, d, -left * r, -right * r);

    /* The skids rub against the way they move. */
    double lever = nh_param(p, PARAM_SKID), across = d->turning * lever;
    double fast = sqrt(d->speed * d->speed + across * across + 4e-6);
    double rub = skid_friction * (1 - on_wheels) * mass * gravity;
    d->speed += (left + right - rub * d->speed / fast) / mass * dt;
    d->turning += ((right - left) * half - rub * lever * across / fast) / yaw_inertia * dt;
    double turn = d->turning * dt, go = d->speed * dt;
    d->x += go * cos(d->yaw + turn / 2);
    d->y += go * sin(d->yaw + turn / 2);
    d->yaw += turn;
    d->path += fabs(go);
    tell(p, d, false);

    /* One wheel in the air is a fright, no fall: the weight stays on the table. */
    if (!d->hangs && (edge_left < 0 || edge_right < 0))
        say(p, "one wheel hangs over the edge\n");
    d->hangs = edge_left < 0 || edge_right < 0;
    double weight = fmin(inside(p, d, 0, 0) - 0.02, fmin(inside(p, d, lever, 0), inside(p, d, -lever, 0)));
    if ((weight < 0 || (edge_left < 0 && edge_right < 0)) && !d->fallen) {
        d->fallen = true;
        say(p, "FELL OFF THE TABLE\n");
        nh_fault(p, "the car has left the table: both wheels, a skid or its weight are beyond the edge");
    }

    if (fabs(d->speed) < 1e-3 && fabs(d->turning) < 0.02 && fabs(wl) < 0.05 && fabs(wr) < 0.05) {
        d->still += dt;
        if (d->moving && d->still >= 0.1) {
            d->moving = false;
            judge(p, d);
        }
    } else {
        d->still = 0;
        d->moving = true;
    }
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    ((desk *)state)->pace = 1e-3;
    nh_friction(p, PIN_LEFT, 0, 1e-5);
    nh_friction(p, PIN_RIGHT, 0, 1e-5);
    nh_inertia(p, PIN_LEFT, wheel_inertia);
    nh_inertia(p, PIN_RIGHT, wheel_inertia);
    /* The shafts to the sensors carry news and never turn. */
    const int news[] = {PIN_BODY, PIN_FL, PIN_FR, PIN_RL, PIN_RR};
    for (int i = 0; i < 5; i++) {
        nh_inertia(p, news[i], 1);
        nh_friction(p, news[i], 1e9, 0);
    }
    tell(p, state, false);
    nh_wake_at(p, nh_now(p) + NH_MS);
}

const nh_model desk_model = {.name = "desk", .state_size = sizeof(desk), .power = power, .wake = wake};
