/* What finger and wrist do. The servos hold positions by themselves; this decides how fast, how hard and until when.
 *
 * How hard the finger pushes is told by the current of its motor. While the finger moves freely the current is that of
 * friction alone; what comes on top when it meets something is force:
 *
 *     N = (I - I_free) * 6.5 mA * 2.226 Nm/A * 0.477 / length
 *
 * 2.226 Nm/A and the 52.3 % that the gears lose under load are the numbers of the STS3215 at 12 V. Pieces differ, so
 * the result is an estimate; the friction is measured anew with every movement.
 */
#include "gripper.h"
#include "hal.h"

#define DEGREES(x) ((int32_t)((x) * 4096 / 360))
#define NEWTON_MM (0.0065f * 2.226f * 0.477f * 1000.0f) /* force times length per count of current */

enum {
    OPEN_SPEED = DEGREES(30), /* 31 mm/s at the tips of 60 mm fingers */
    HARD_SPEED = DEGREES(20),
    SOFT_SPEED = DEGREES(10), /* 10 mm/s: the turning motor alone must not squash a cup */
    WRIST_SPEED = DEGREES(45),
    OPEN_LIMIT = 300, /* 0.1 % of what the motor can: 14 N at the tip */
    SOFT_LIMIT = 100, /* 3.4 N, should the contact be missed */
    STAND_LIMIT = 200,
    WRIST_LIMIT = 400,
    USUAL_FRICTION = 14,       /* counts, of a servo that has not been measured */
    WRIST_RANGE = DEGREES(90), /* to each side: a wrist that turns on tears the cable */
    LAST = 4095,
    EDGE = 20, /* steps: so near to the zero of its servo no shaft is held */
    CLOSED_ZONE = DEGREES(2),
    NEAR = DEGREES(1),
    PRESS = DEGREES(4), /* so far inside the thing lies the goal while the finger presses. Not at `closed`: a servo
                           whose finger is held up walks on in its mind and has to come all the way back to open */
    MOVES = 4,          /* steps: less is noise of the sensor */
    SETTLE_MS = 300,    /* a movement that begins says nothing about friction */
    STILL_MS = 150,     /* what does not move for so long stands */
    BLOCKED_MS = 600,
    AGAIN_MS = 10000, /* a hard grip is renewed: plastic gives way */
};

#define UNKNOWN (1000 * 16)

typedef enum { STANDS, OPENING, LETTING_GO, CLOSING, SQUEEZING, HOLDING } finger_phase;

servo_state servos[SERVOS];

static struct {
    finger_phase phase;
    bool hard;
    uint32_t since, still_since;
    int32_t smooth; /* current in 1/16 count, mean of some 4 rounds */
    int32_t free;   /* the lowest of it in this movement, while nothing was in the way */
    int32_t known;  /* the same from the movement before; UNKNOWN after the servos woke up */
    int32_t place;  /* where the grip closed */
    int32_t seen;   /* where it was when it moved last */
    int32_t rounds; /* in a row with contact */
    int32_t pace;   /* speed it was told, steps/s */
    float newton;
} finger;

static struct {
    bool turning;
    bool stop_due; /* it is to stop and has not confirmed that */
    int32_t goal, seen;
    uint32_t still_since;
} wrist;

static int32_t size_of(int32_t value) {
    return value < 0 ? -value : value;
}

/* Counts of current above friction that end the soft grip. */
static int32_t contact(void) {
    return (int32_t)((float)(set.soft * set.length_mm) * 0.1f / NEWTON_MM);
}
/* What the servo may give, 0.1 %, for the force of the hard grip: 9, 14, 19 and 25 N came out at 20, 30, 40 and 50 %
 * with fingers of 60 mm. A bottle of 0.53 kg needs 8.7 N where friction is 0.3. */
static int32_t squeeze_limit(void) {
    int32_t limit = 20 + set.hard * set.length_mm / 3;
    return limit > 500 ? 500 : limit;
}

/* How far the finger is open, steps. */
static int32_t gap(void) {
    int32_t open = servos[FINGER].position - set.closed;
    return set.open > set.closed ? open : -open;
}
/* `steps` further inwards than `from`. */
static int32_t inwards(int32_t from, int32_t steps) {
    return set.open > set.closed ? from - steps : from + steps;
}

float finger_degrees(void) {
    return (float)gap() * 360.0f / 4096.0f;
}
float wrist_degrees(void) {
    int32_t turned = servos[WRIST].position - set.middle;
    return (float)(set.swapped ? -turned : turned) * 360.0f / 4096.0f;
}
float grip_newton(void) {
    return finger.phase == HOLDING || finger.phase == SQUEEZING ? finger.newton : 0.0f;
}
const char *grip_word(void) {
    switch (finger.phase) {
    case OPENING:
    case LETTING_GO:
        return "opening";
    case CLOSING:
    case SQUEEZING:
        return "closing";
    case HOLDING:
        return finger.hard ? "hard" : "soft";
    default:
        return "none";
    }
}
uint32_t grip_round(void) {
    if (finger.phase == CLOSING || finger.phase == SQUEEZING)
        return 10;
    return finger.phase == OPENING || finger.phase == LETTING_GO || wrist.turning ? 20 : 80;
}

void grip_forget(void) {
    finger.phase = STANDS;
    finger.newton = 0;
    finger.free = finger.known = UNKNOWN;
    wrist.turning = wrist.stop_due = false;
}

static void enter(finger_phase phase) {
    finger.phase = phase;
    finger.since = finger.still_since = hal_millis();
    finger.seen = servos[FINGER].position;
    finger.rounds = 0;
}

static void stand(void) {
    bus_move(FINGER, servos[FINGER].position, OPEN_SPEED, STAND_LIMIT);
    enter(STANDS);
}

void grip_begin(void) {
    grip_forget();
    stand();
    bus_move(WRIST, servos[WRIST].position, WRIST_SPEED, STAND_LIMIT);
}

/* A servo that is moved across its zero, by a tremor or by force, brings its shaft back the long way round: a whole
 * turn that nobody asked for. */
bool grip_at_zero(int which, bool held) {
    static int32_t last[SERVOS];
    int32_t now = servos[which].position, step = now - last[which];
    last[which] = now;
    return now < EDGE || now > LAST - EDGE || (held && size_of(step) > 2048);
}

/* The servo counts from 0 to 4095 and does not go across: it would turn the long way round. A shaft that stands more
 * than half a turn from `place`, where it belongs, was turned across by hand. */
static bool reachable(int which, int32_t place) {
    if (size_of(place - servos[which].position) <= 2048)
        return true;
    say(which == FINGER ? "error: finger" : "error: wrist");
    say(" stands beyond the zero of its servo; switch the servos off and turn it back by hand,"
        " or mount its horn half a turn further and teach again\n");
    return false;
}

/* What friction alone takes. */
static int32_t friction(void) {
    return finger.free < finger.known ? finger.free : finger.known;
}
/* A new movement measures it anew. */
static void forget_friction(void) {
    if (finger.free != UNKNOWN)
        finger.known = finger.free;
    finger.free = UNKNOWN;
}

static void move_finger(finger_phase phase, int32_t goal, int32_t speed, int32_t limit) {
    finger.pace = speed;
    bus_move(FINGER, goal, speed, limit);
    enter(phase);
}

static void let_go(void) {
    forget_friction();
    move_finger(LETTING_GO, inwards(servos[FINGER].position, -DEGREES(5)), SOFT_SPEED, OPEN_LIMIT);
}

static void close_on(bool hard) {
    int32_t goal = hard ? inwards(set.closed, PRESS) : set.closed;
    if (!reachable(FINGER, goal))
        return;
    finger.hard = hard;
    finger.newton = 0;
    forget_friction();
    finger.smooth = 0;
    move_finger(CLOSING, goal, hard ? HARD_SPEED : SOFT_SPEED, hard ? squeeze_limit() : SOFT_LIMIT);
}

/* How far the wrist goes to one side, `way` 1 or -1 as the servo counts. */
static int32_t wrist_end(int32_t way) {
    int32_t end = set.middle + way * WRIST_RANGE;
    return end < EDGE ? EDGE : end > LAST - EDGE ? LAST - EDGE : end;
}

static void wrist_to(int32_t goal) {
    wrist.goal = goal;
    wrist.turning = true;
    wrist.stop_due = false;
    wrist.still_since = hal_millis();
    wrist.seen = servos[WRIST].position;
    bus_move(WRIST, goal, WRIST_SPEED, WRIST_LIMIT);
}

/* LEFT and RIGHT: `steps` to the side `way`, 0: to its end. Somebody may have turned the wrist further by hand while
 * the servos were off. A button never brings it back then by turning it the other way: from there only the way back is
 * free. */
static void turn(int32_t way, int32_t steps) {
    if (!reachable(WRIST, set.middle))
        return;
    int32_t end = wrist_end(way);
    int32_t from = steps && wrist.turning ? wrist.goal : servos[WRIST].position; /* "right 10" twice is 20 */
    if ((end - from) * way <= 0) {
        if (steps && wrist.turning)
            return;        /* it is on its way to that end already */
        grip_stop_wrist(); /* whoever holds a button does not want it to go on the other way either */
        say("note: the wrist does not turn further to this side; it stands at ");
        say_tenths(wrist_degrees());
        say(" deg\n");
        return;
    }
    int32_t goal = from + way * steps;
    wrist_to(steps == 0 || (goal - end) * way > 0 ? end : goal);
}

/* Whoever made it turn. It stands where braking with 3000 steps/s2 ends, wherever that is: no range pulls it on. It is
 * asked afresh, because an old place would pull it back. Without an answer nobody knows where it is: then the next
 * round stops it. */
void grip_stop_wrist(void) {
    if (!wrist.turning)
        return;
    wrist.stop_due = true;
    if (!bus_ask(WRIST, &servos[WRIST]))
        return;
    int32_t speed = servos[WRIST].speed;
    wrist_to(servos[WRIST].position + speed * size_of(speed) / 6000);
    wrist.stop_due = bus_unheard(WRIST);
}

void grip_do(action what, int32_t value) {
    int32_t left = set.swapped ? 1 : -1;
    switch (what) {
    case DO_OPEN:
        if (reachable(FINGER, set.open)) {
            forget_friction();
            move_finger(OPENING, set.open, OPEN_SPEED, OPEN_LIMIT);
        }
        break;
    case DO_SOFT:
        if (finger.phase == HOLDING && !finger.hard)
            break;
        /* It has to feel the friction of a free finger first, and it has to let go of what it squeezes. */
        if (finger.phase == HOLDING || finger.phase == SQUEEZING || friction() == UNKNOWN)
            let_go();
        else
            close_on(false);
        break;
    case DO_HARD:
        close_on(true);
        break;
    case DO_WRIST:
        if (reachable(WRIST, set.middle)) {
            int32_t goal = set.middle + (set.swapped ? -value : value);
            wrist_to(goal < wrist_end(-1) ? wrist_end(-1) : goal > wrist_end(1) ? wrist_end(1) : goal);
        }
        break;
    case DO_LEFT:
        turn(left, value);
        break;
    case DO_RIGHT:
        turn(-left, value);
        break;
    default:
        break;
    }
}

static void hold(int32_t goal, int32_t limit) {
    finger.place = servos[FINGER].position;
    move_finger(HOLDING, goal, SOFT_SPEED, limit);
}

static void squeeze(void) {
    move_finger(SQUEEZING, inwards(servos[FINGER].position, PRESS), HARD_SPEED, squeeze_limit());
}

static void measure(void) {
    int32_t free = friction();
    if (free == UNKNOWN)
        free = USUAL_FRICTION * 16;
    finger.newton = (float)(finger.smooth - free) / 16.0f * NEWTON_MM / (float)set.length_mm;
    if (finger.newton < 0)
        finger.newton = 0;
}

static void tell_grip(void) {
    say("note: ");
    say(finger.hard ? "hard" : "soft");
    say(" grip with ");
    say_tenths(finger.newton);
    say(" N at ");
    say_tenths(finger_degrees());
    say(" deg\n");
}

static void finger_step(void) {
    const servo_state *now = &servos[FINGER];
    uint32_t t = hal_millis();
    if (size_of(now->position - finger.seen) >= MOVES) {
        finger.seen = now->position;
        finger.still_since = t;
    }
    uint32_t still = t - finger.still_since, age = t - finger.since;
    bool stands = still >= STILL_MS && age >= SETTLE_MS; /* it takes a while to begin, too */

    /* The first tenth of a second of a movement is that of the motor alone. */
    if (age < 100)
        finger.smooth = now->current * 16;
    else
        finger.smooth += (now->current * 16 - finger.smooth) / 4;
    /* Only at full pace: a finger that slows down needs no current at all. */
    int32_t pace = size_of(now->speed);
    if (age >= SETTLE_MS && pace > finger.pace * 7 / 8 && pace < finger.pace * 9 / 8 && finger.smooth < finger.free)
        finger.free = finger.smooth;

    switch (finger.phase) {
    case STANDS:
        break;
    case OPENING:
        if (size_of(now->position - set.open) < NEAR && stands) {
            enter(STANDS);
            say("note: fingers open\n");
        } else if (still >= BLOCKED_MS) {
            stand();
            say("note: finger blocked at ");
            say_tenths(finger_degrees());
            say(" deg\n");
        }
        break;
    case LETTING_GO:
        if (stands)
            close_on(false);
        break;
    case CLOSING:
        finger.rounds = age >= 100 && finger.smooth - friction() >= contact() * 16 ? finger.rounds + 1 : 0;
        if (gap() < CLOSED_ZONE && (stands || !finger.hard)) {
            stand();
            say("note: nothing between the fingers\n");
        } else if (finger.hard) {
            if (stands)
                squeeze();
        } else if (finger.rounds >= 2 || stands) {
            measure();
            hold(now->position, STAND_LIMIT);
            tell_grip();
        }
        break;
    case SQUEEZING:
        if (stands) {
            bool first = finger.newton == 0;
            measure();
            if (gap() < CLOSED_ZONE) {
                stand();
                say("note: the fingers are empty\n");
                break;
            }
            /* Half the current is a quarter of the heat; the gears hold the rest. */
            hold(inwards(now->position, PRESS), squeeze_limit() / 2);
            if (first)
                tell_grip();
        }
        break;
    case HOLDING:
        /* The thing slips or gives way, or ten seconds are over. */
        if (finger.hard && (age >= AGAIN_MS || size_of(now->position - finger.place) > NEAR))
            squeeze();
        break;
    }
}

static void wrist_step(void) {
    if (!wrist.turning || wrist.stop_due)
        return;
    const servo_state *now = &servos[WRIST];
    uint32_t t = hal_millis();
    if (size_of(now->position - wrist.seen) >= MOVES) {
        wrist.seen = now->position;
        wrist.still_since = t;
    }
    uint32_t still = t - wrist.still_since;
    bool there = size_of(now->position - wrist.goal) < NEAR;
    if ((there && still >= STILL_MS) || still >= BLOCKED_MS) {
        wrist.turning = false;
        if (!there)
            bus_move(WRIST, now->position, WRIST_SPEED, STAND_LIMIT);
        say(there ? "note: wrist at " : "note: wrist blocked at ");
        say_tenths(wrist_degrees());
        say(" deg\n");
    }
}

/* A loose contact must not turn "stop" into "go on". */
static void remind(void) {
    if (bus_unheard(FINGER))
        bus_repeat(FINGER);
    if (wrist.stop_due)
        grip_stop_wrist();
    else if (bus_unheard(WRIST))
        bus_repeat(WRIST);
}

void grip_step(void) {
    remind();
    finger_step();
    wrist_step();
}
