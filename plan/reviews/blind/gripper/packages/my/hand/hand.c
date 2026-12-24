/* Two shafts, what is between the fingers, and what an onlooker says about it. */
#include "nh_model.h"

#define STEP (500 * NH_US)
#define GRAVITY 9.81
#define DEGREE 0.017453292519943295

typedef struct {
    double rest[2];   /* where the shaft stood when it was still last, degrees */
    nh_time still[2]; /* since when it has been slow */
    double force;     /* of the finger on the thing, N */
    double held;      /* angle of the shaft at which the thing stopped the finger, rad */
    double lifted_s;  /* for how long the thing has hung */
    nh_time step;     /* since the last look */
    uint8_t moving[2], fast[2];
    uint8_t rests;  /* the finger stands against the thing */
    uint8_t inside; /* the fingers were wide enough open to take the thing between them */
    uint8_t touched, crushed, lifted, dropped, minutes;
} hand_state;

/* A shaft of the simulation counts from where it stood at the beginning; a servo has an angle of its own there. */
static double degrees(nh_part *p, int which) {
    return which ? nh_angle(p, PIN_WRIST) / DEGREE + nh_param(p, PARAM_WRIST_START)
                 : nh_angle(p, PIN_FINGER) / DEGREE + nh_param(p, PARAM_FINGER_START);
}

static void say(nh_part *p, const char *text) {
    while (*text)
        nh_console(p, (uint8_t)*text++);
}
static void number(nh_part *p, double value, int digits) {
    if (value < 0) {
        say(p, "-");
        value = -value;
    }
    uint32_t scale = digits ? 10 : 1;
    uint32_t n = (uint32_t)(value * scale + 0.5);
    char text[12];
    int at = 11;
    text[at] = 0;
    if (digits) {
        text[--at] = (char)('0' + n % 10);
        text[--at] = '.';
        n /= 10;
    }
    do {
        text[--at] = (char)('0' + n % 10);
        n /= 10;
    } while (n && at > 0);
    say(p, text + at);
}
static const char *thing_name(int thing) {
    return thing == 1 ? "cup" : "bottle";
}

/* Says when a shaft leaves the place where it stood, by more than play and rounding of its sensor, and when it
 * comes to rest again. */
static void watch(nh_part *p, hand_state *s, int which, int pin) {
    static const char *const names[2] = {"finger", "wrist"};
    double angle = degrees(p, which), speed = nh_speed(p, pin) / DEGREE;
    double size = speed < 0 ? -speed : speed, away = angle - s->rest[which];
    if (away < 0)
        away = -away;
    if (!s->moving[which] && away > 0.6) {
        s->moving[which] = 1;
        say(p, names[which]);
        say(p, " moves\n");
    }
    if (size > nh_param(p, PARAM_FASTEST) && !s->fast[which]) {
        s->fast[which] = 1;
        say(p, names[which]);
        say(p, " too fast\n");
    }
    if (size > 0.5)
        s->still[which] = nh_now(p);
    else if (s->moving[which] && nh_now(p) - s->still[which] > 200 * NH_MS) {
        s->moving[which] = 0;
        s->rest[which] = angle;
        say(p, names[which]);
        say(p, " rests at ");
        number(p, angle, 0);
        say(p, " deg\n");
    }
}

/* Lets the finger feel the thing: `torque` pushes it open.
 *
 * While the finger moves this is a torque on its shaft. While it rests it is a stop instead, because a shaft that rests
 * under the torque of another part never started again, whatever its own motor did (found by trial with the model of
 * the STS3215: 97 % of full power against 2.5 N). What the gears do then is computed here with the numbers of that
 * servo: they take DRY from the motor and lose 52.3 % of the rest, both ways. */
static void press(nh_part *p, hand_state *s, double way, double torque) {
    const double kept = 0.477, dry = 0.2, free = 1000;
    double angle = nh_angle(p, PIN_FINGER), speed = nh_speed(p, PIN_FINGER);
    double low = -free, high = free;
    if (s->rests) {
        double away = angle - s->held;
        if (away > 1e-3 || away < -1e-3)
            s->rests = 0;
    } else if (torque > 0 && speed < 1e-4 && speed > -1e-4) {
        s->rests = 1;
        s->held = angle; /* one place, not a new one at every look: a finger that creeps costs a lot of computing */
    }
    if (torque <= 0)
        s->rests = 0;
    if (s->rests) {
        double inwards = -way * nh_on_shaft(p, PIN_FINGER).torque; /* of the motor, `dry` already taken off */
        double bears = (inwards > 0 ? inwards + 2 * dry : dry) / kept;
        if (torque < bears) {
            if (inwards * kept <= torque * 1.02 + 0.002) {
                if (way > 0)
                    low = s->held;
                else
                    high = s->held;
            }
            torque = 0;
        }
    }
    nh_stops(p, PIN_FINGER, low, high);
    nh_torque(p, PIN_FINGER, way * (torque + nh_stimulus(p, STIM_PUSH_FINGER)));
    nh_torque(p, PIN_WRIST, nh_stimulus(p, STIM_PUSH_WRIST));
}

static void contact(nh_part *p, hand_state *s) {
    int thing = (int)(nh_stimulus(p, STIM_THING) + 0.5);
    double way = nh_param(p, PARAM_WAY), length = nh_param(p, PARAM_LENGTH);
    double push = 0;
    if (thing && !s->dropped) {
        double open = way * (degrees(p, 0) - nh_param(p, PARAM_CLOSED)) * DEGREE;
        /* A finger as long as the chord: width = length x angle is near enough, and the force counts. */
        double deep = nh_param(p, PARAM_WIDTH) - length * open;
        double stiff = nh_param(p, thing == 1 ? PARAM_CUP_STIFFNESS : PARAM_BOTTLE_STIFFNESS);
        /* A tenth of the critical damping of a light thing, so that it does not ring for ever. */
        double loss = stiff * 0.004 * -way * nh_speed(p, PIN_FINGER) * length;
        if (deep <= 0)
            s->inside = 1;
        if (deep > 0 && s->inside) {
            push = stiff * deep + loss;
            if (push < 0)
                push = 0;
        }
    }
    s->force = push;
    press(p, s, way, push * length);
    if (!thing) {
        s->inside = s->touched = s->crushed = s->lifted = s->dropped = 0;
        s->lifted_s = 0;
        s->minutes = 0;
        return;
    }
    if (push > 0 && !s->touched) {
        s->touched = 1;
        say(p, "finger touches ");
        say(p, thing_name(thing));
        say(p, "\n");
    }
    if (thing == 1 && push > nh_param(p, PARAM_CUP_LIMIT) && !s->crushed) {
        s->crushed = 1;
        say(p, "cup crushed by ");
        number(p, push, 1);
        say(p, " N\n");
    }
    if (nh_stimulus(p, STIM_LIFT) > 0.5 && !s->dropped) {
        double weight = nh_param(p, thing == 1 ? PARAM_CUP_MASS : PARAM_BOTTLE_MASS) * GRAVITY;
        if (2 * nh_param(p, PARAM_FRICTION) * push < weight) {
            s->dropped = 1;
            say(p, thing_name(thing));
            say(p, " dropped\n");
        } else {
            if (!s->lifted) {
                s->lifted = 1;
                say(p, thing_name(thing));
                say(p, " lifted with ");
                number(p, push, 1);
                say(p, " N\n");
            }
            s->lifted_s += (double)s->step / (double)NH_S;
            if (s->lifted_s >= 60.0 * (s->minutes + 1)) {
                s->minutes++;
                say(p, thing_name(thing));
                say(p, " held for ");
                number(p, s->minutes, 0);
                say(p, " min with ");
                number(p, push, 1);
                say(p, " N\n");
            }
        }
    }
}

static void power(nh_part *p, void *state, bool on) {
    hand_state *s = state;
    if (!on)
        return;
    s->rest[0] = degrees(p, 0);
    s->rest[1] = degrees(p, 1);
    nh_inertia(p, PIN_FINGER, 6e-5); /* 50 g of finger with their middle 35 mm from the axis, estimate */
    nh_inertia(p, PIN_WRIST, 4e-4);  /* the gripper itself, 300 g, or with the bottle upright; estimate */
    s->step = STEP;
    nh_wake_at(p, nh_now(p) + STEP);
}
static void wake(nh_part *p, void *state) {
    hand_state *s = state;
    contact(p, s);
    watch(p, s, 0, PIN_FINGER);
    watch(p, s, 1, PIN_WRIST);
    double fastest =
        nh_speed(p, PIN_FINGER) * nh_speed(p, PIN_FINGER) + nh_speed(p, PIN_WRIST) * nh_speed(p, PIN_WRIST);
    s->step = fastest > 1e-8 ? STEP : 10 * STEP; /* nothing turns: five milliseconds do */
    nh_wake_at(p, nh_now(p) + s->step);
}
/* `?` asks for the true force and angles. */
static void console(nh_part *p, void *state, uint8_t byte) {
    hand_state *s = state;
    if (byte != '?')
        return;
    say(p, "force ");
    number(p, s->force, 1);
    say(p, " N finger ");
    number(p, degrees(p, 0), 1);
    say(p, " deg wrist ");
    number(p, degrees(p, 1), 1);
    say(p, " deg\n");
}
const nh_model hand = {
    .name = "hand",
    .state_size = sizeof(hand_state),
    .power = power,
    .wake = wake,
    .console = console,
};
