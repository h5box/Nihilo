/* The hub of `examples/arm6`: three joints with their motors on CAN, three STS3215 on a wire, and
 * somebody who writes lines. */
#include "hub.h"
#include "bench.h"
#include "joint_node.h"
#include "sts.h"

enum { CAN = HUB_ON_CAN, TICK = 40, REST_TICKS = 2 };

/* As in registry/servo/sts3215/package.nhl. */
static const sts_kind STS = {{2.2617, 4.1581, 0.023423, 0.037772, 0.14907, 2.265e-08, 0.1547, 3.607e-08, 0.14451,
                              0.25712, 0.0017805, 0.00068938, 0.11593, 9.9855, 0.06767},
                             0.17827,
                             4.9164,
                             14,
                             0.03};

static hub H;
static bench B[CAN];
static joint J[CAN];
static joint_node NODE[CAN];
static double ZERO[CAN];
static sts S[HUB_SERVOS];
static shaft_load LOAD[HUB_SERVOS];
static bool CUT[HUB_JOINTS], CLOSED;
static bool SHORT, DEAD_SHORT, UNREAD; /* behind the switch; the switch itself; the monitor */
static bool SWITCH, TRIPPED;
static int32_t BEHIND_MV;
static uint64_t NOW; /* ps */
static char SAID[4000];
static double BUSY_US; /* what the wire of the servos had to carry in the last tick */
static double BUSIEST_US;
static double FASTEST[HUB_JOINTS];
static float PACE;        /* after power-up */
static bool WHOLE;        /* the joints carry the arm */
static double BEARS[CAN]; /* what of `load_torque` is its weight, Nm */

static double at(int i) {
    return 180 / M_PI * (i < CAN ? bench_position(&B[i]) - ZERO[i] : S[i - CAN].m.angle);
}

void board_say(const char *text) {
    if (strlen(SAID) + strlen(text) < sizeof SAID)
        strcat(SAID, text);
}

void board_frame(const joint_can_frame *in) {
    joint_can_frame out;
    for (int i = 0; i < CAN; i++)
        if (!CUT[i] && joint_node_hear(&NODE[i], in, &out))
            hub_frame(&H, &out);
}

void board_servos(const uint8_t *bytes, size_t n) {
    static sts_answer a[HUB_SERVOS];
    bool answers[HUB_SERVOS] = {0};
    for (int i = 0; i < HUB_SERVOS; i++)
        for (size_t k = 0; k < n; k++)
            if (CLOSED && !CUT[CAN + i])
                answers[i] |= sts_hear(&S[i], &STS, bytes[k], NOW + k * 10000000, &a[i]);
    BUSY_US += (double)n * 10;
    double last = 0;
    for (int i = 0; i < HUB_SERVOS; i++)
        if (answers[i]) {
            last = fmax(last, (double)a[i].after * 1e-6 + a[i].length * 10);
            for (int k = 0; k < a[i].length; k++)
                hub_servo_byte(&H, a[i].bytes[k]);
        }
    BUSY_US += last;
}

/* What the arm of examples/arm6 weighs, in the plane in which it bends, with its masses once more by hand: here for the
 * sum of the lever arms, in the hub from link to link. One that lets go is caught by somebody. */
static void weigh(void) {
    const double q2 = at(1) * M_PI / 180, q3 = q2 + at(2) * M_PI / 180, q4 = q3 + S[0].m.angle, c5 = cos(S[1].m.angle);
    const double wrist = (0.074 * 0.0416 + (0.072 + 0.020) * 0.0595 + (0.072 * 0.0356 + 0.020 * 0.0702) * c5 -
                          0.072 * 0.0123 * sin(S[1].m.angle)) *
                             sin(q4) +
                         0.074 * 0.0003 * cos(q4);
    const double elbow = (0.213 * 0.0417 + 0.166 * 0.120) * sin(q3) + wrist;
    const double shoulder = (1.844 * 0.1122 + 0.040 * 0.120 + 0.379 * 0.120) * sin(q2) + elbow;
    const double all[CAN] = {0, 9.80665 * shoulder, 9.80665 * elbow};
    for (int i = 0; i < CAN; i++) {
        const double now = WHOLE && J[i].state == JOINT_RUNNING ? all[i] : 0;
        B[i].load_torque += now - BEARS[i];
        BEARS[i] = now;
    }
}

/* What somebody feels who is in its way, Nm: the arm bears its own weight. */
static double presses(int i) {
    return fabs(B[i].torque * B[i].ratio + BEARS[i]);
}

static void run(double seconds) {
    joint_can_frame out;
    for (long n = lround(seconds * HUB_HERTZ); n > 0; n--) {
        BUSY_US = 0;
        weigh();
        /* The monitor lets go when it is told to, before the switch closes again. */
        TRIPPED = TRIPPED && !(H.rail.state != RAIL_SHORTED && !SWITCH);
        const bool now = hub_tick(&H, &(rail_sight){CLOSED, !UNREAD, TRIPPED, 24000, BEHIND_MV});
        SWITCH = now && CLOSED;
        TRIPPED |= SWITCH && SHORT;
        /* What is at rest behind it takes 100 V a second out of the capacitors. */
        BEHIND_MV = DEAD_SHORT ? 23300 : SHORT ? 0 : SWITCH ? 24000 : BEHIND_MV > 200 ? BEHIND_MV - 200 : 0;
        BUSIEST_US = fmax(BUSIEST_US, BUSY_US);
        for (int i = 0; i < CAN; i++) {
            for (int k = 0; k < TICK; k++) {
                bench_step(&B[i], &J[i]);
                if (k % 20 == 0 && joint_node_speaks(&NODE[i], &out) && !CUT[i])
                    hub_frame(&H, &out);
            }
            FASTEST[i] = fmax(FASTEST[i], fabs(B[i].speed / B[i].ratio));
        }
        for (int i = 0; i < HUB_SERVOS; i++) {
            for (int k = 0; k < REST_TICKS; k++)
                if (CLOSED)
                    sts_tick(&S[i], &STS, 12, &LOAD[i], 25);
                else
                    motor_step(&STS.motor, &S[i].m, &LOAD[i], BRIDGE_OPEN, 0, 25, TICK_SECONDS);
            FASTEST[CAN + i] = fmax(FASTEST[CAN + i], fabs(S[i].m.speed));
        }
        NOW += 2000000000;
    }
}

/* What comes back at once, or within some ticks. */
static const char *say(const char *line) {
    SAID[0] = 0;
    for (; *line; line++)
        hub_char(&H, *line);
    hub_char(&H, '\n');
    return SAID;
}

static void hears(const char *line, const char *answer) {
    if (strcmp(say(line), answer)) {
        printf("FAIL %s: \"%s\", not \"%s\"\n", line, SAID, answer);
        failures++;
    } else {
        printf("ok   %s: %s", line, SAID);
    }
}

static void told(const char *what) {
    IS(what, strstr(SAID, what) != NULL, true);
    if (!strstr(SAID, what))
        printf("     said: %s\n", SAID);
}

static void power_joint(int i) {
    BEARS[i] = 0;
    bench_init(&B[i], false);
    B[i].dice = (uint64_t)i * 77 + 1;
    B[i].encoder_bent = 0;
    joint_config c = bench_config(&B[i]);
    c.failed = JOINT_DAMP;
    const joint_calibration truth = bench_truth(&B[i]);
    joint_node_init(&NODE[i], &J[i], &c, (uint8_t)(i + 1), NULL);
    joint_init(&J[i], &c, &truth);
}

static void stand_up(void) {
    memset(CUT, 0, sizeof CUT);
    CLOSED = true;
    SHORT = DEAD_SHORT = UNREAD = SWITCH = TRIPPED = false;
    BEHIND_MV = 0;
    BUSIEST_US = 0;
    WHOLE = true;
    hub_init(&H);
    PACE = H.group.pace;
    H.servos_mv = 11800;
    for (int i = 0; i < CAN; i++)
        power_joint(i);
    for (int i = 0; i < HUB_SERVOS; i++) {
        memset(&S[i], 0, sizeof S[i]);
        S[i].m.angle = (i - 1) * 0.2;
        sts_start(&S[i], &STS, 25);
        S[i].reg[STS_ID] = S[i].kept[STS_ID] = (uint8_t)(CAN + 1 + i);
        LOAD[i] = (shaft_load){.torque = 0, .inertia = 0.002, .low = -3, .high = 3};
    }
    run(0.02);
    hears("start", "no: press the stop and let it go first: then the power comes\n");
    IS("no power yet", SWITCH, false);
    CLOSED = false;
    run(0.01);
    hears("start", "no: the stop is pressed\n");
    CLOSED = true;
    run(0.002);
    for (int i = 0; i < HUB_SERVOS; i++) {
        sts_wakes(&S[i], &STS);
        S[i].reg[STS_ID] = (uint8_t)(CAN + 1 + i);
    }
    run(0.08);
    hears("start", "no: joint 1 does not know its place: here\n");
    /* Right within half a turn of the rotor, 12 degrees; the encoder knows the rest. */
    say("here 0 -20 35.5");
    told("ok joint 1 3 ");
    told("ok joint 2 3 ");
    told("ok joint 3 3 ");
    run(0.05);
    for (int i = 0; i < CAN; i++)
        ZERO[i] = bench_position(&B[i]) - (double)J[i].position;
    hears("speed 100", "ok\n");
    hears("start", "ok\n");
    run(0.05);
    memset(FASTEST, 0, sizeof FASTEST);
}

static const double FAR[HUB_JOINTS] = {40, 30, -50, 45, -60, 90};
#define GO_FAR "go 40 30 -50 45 -60 90"

static void at_far(void) {
    for (int i = 0; i < HUB_JOINTS; i++)
        /* The servo has no integral part: friction leaves it some steps away. */
        BETWEEN("at the goal, degrees", at(i) - FAR[i], i < CAN ? -0.4 : -1.7, i < CAN ? 0.4 : 1.7);
}

static void moves_all(void) {
    stand_up();
    say("where");
    told("ok on ");
    told(" -11.4 0.0 11.4\n");
    double from[HUB_JOINTS];
    for (int i = 0; i < HUB_JOINTS; i++)
        from[i] = at(i);
    BETWEEN("about what was said", from[1], -32, -8);
    hears(GO_FAR, "ok\n");
    run(0.4);
    /* All have done the same share of their way. */
    const double share = (at(0) - from[0]) / (FAR[0] - from[0]);
    BETWEEN("on the way", share, 0.1, 0.9);
    for (int i = 1; i < HUB_JOINTS; i++)
        BETWEEN("in step", (at(i) - from[i]) / (FAR[i] - from[i]) - share, -0.08, 0.08);
    say("where");
    told("ok moving");
    run(3);
    told("there");
    at_far();
    for (int i = 0; i < HUB_JOINTS; i++)
        BETWEEN("fastest, rad/s", FASTEST[i], 0.1, 2.5);
    for (int i = 0; i < HUB_SERVOS; i++)
        IS("torque limit", sts_word(&S[i], STS_TORQUE_LIMIT), 330);
    /* The next question comes four ticks after the first, a goal after five. */
    BETWEEN("the wire of the servos, us", BUSIEST_US, 500, 6000);

    hears("rest", "ok\n");
    hears("off", "ok\n");
    run(0.05);
    for (int i = 0; i < CAN; i++)
        IS("off", J[i].state, JOINT_OFF);
    for (int i = 0; i < HUB_SERVOS; i++)
        IS("off", S[i].reg[STS_TORQUE], 0);
    hears(GO_FAR, "no: it is off: start\n");
    say("where");
    told("ok off");
}

static void others_rest(int but) {
    double before[HUB_JOINTS];
    run(0.4);
    for (int i = 0; i < HUB_JOINTS; i++)
        before[i] = at(i);
    run(0.3);
    for (int i = 0; i < HUB_JOINTS; i++)
        if (i != but)
            BETWEEN("held, degrees", at(i) - before[i], -0.3, 0.3);
    hears(GO_FAR, "no: something stopped it: clear\n");
    hears("start", "no: something stopped it: clear\n");
}

static void again(void) {
    hears("clear", "ok\n");
    run(0.1);
    hears("start", "ok\n");
    hears(GO_FAR, "ok\n");
    run(4);
    told("there");
    at_far();
}

static void on_the_way(void) {
    stand_up();
    hears(GO_FAR, "ok\n");
    run(0.5);
    SAID[0] = 0;
}

static void servo_cut(void) {
    on_the_way();
    CUT[4] = true;
    run(0.06);
    told("stopped: joint 5 says nothing\n");
    say("where");
    told(" ? ");
    others_rest(4);
    CUT[4] = false;
    again();
}

static void joint_cut(void) {
    on_the_way();
    CUT[1] = true;
    run(0.06);
    told("stopped: joint 2 says nothing\n");
    others_rest(1);
}

static void blocked(void) {
    on_the_way();
    LOAD[2].low = LOAD[2].high = S[2].m.angle;
    run(0.5);
    told("stopped: joint 6 is held by something\n");
    others_rest(-1);
    LOAD[2].low = -3, LOAD[2].high = 3;
    again();
    hears("go 0 0 0 0 0 0", "ok\n");
    run(0.5);
    SAID[0] = 0;
    B[2].blocked = true;
    run(0.5);
    told("stopped: joint 3 is held by something\n");
}

/* Something holds a joint for a while and lets go. The limit of the way is 2 rad/s; a joint that shoots off hits. */
static void let_go(void) {
    static const double HELD_S[] = {0.03, 0.07, 0.09};
    for (int joint = 0; joint < CAN; joint++)
        for (int k = 0; k < 3; k++) {
            on_the_way();
            memset(FASTEST, 0, sizeof FASTEST);
            B[joint].blocked = true;
            run(HELD_S[k]);
            B[joint].blocked = false;
            run(5);
            told("there");
            at_far();
            for (int i = 0; i < CAN; i++)
                BETWEEN("fastest, rad/s", FASTEST[i], 0.1, 2.2);
        }
}

/* Presses with no more than it needs, and not for long. */
static void elbow_presses(void) {
    on_the_way();
    B[2].blocked = true;
    double most = 0;
    for (int k = 0; k < 250; k++) {
        run(0.002);
        most = fmax(most, fabs((double)J[2].torque));
    }
    BETWEEN("torque, Nm", most, 1, 3.3);
    told("stopped: joint 3 is held by something\n");
}

/* 1.9 kg at 240 mm, also when the arm sets out before the spring has taken the weight. */
static void weight(void) {
    for (int sign = -1; sign <= 1; sign += 2)
        for (int k = 0; k < 2; k++) {
            stand_up();
            hears("off", "ok\n");
            run(0.1);
            B[1].load_torque = BEARS[1] + sign * 4.5;
            B[1].load_inertia = 0.11;
            hears("start", "ok\n");
            run(k ? 0.5 : 0.004);
            hears(GO_FAR, "ok\n");
            bool waited = false;
            for (int n = 0; n < 1500; n++) {
                run(0.002);
                waited |= H.group.waits_for >= 0;
            }
            IS("taken for a hand", waited, false);
            told("there");
        }
}

/* As the first of all, by the line of the page: nothing but that and the hub's questions reaches the joint. */
static void calibrates(void) {
    stand_up();
    WHOLE = false;
    hears("off", "ok\n");
    run(0.1);
    say("do 2 2 0");
    run(0.5);
    IS("at it", J[1].state, JOINT_CALIBRATING);
    IS("the others wait", J[0].state, JOINT_OFF);
    hears("start", "no: joint 2 is being calibrated\n");
    SAID[0] = 0;
    run(8);
    told("calibration: joint 2 is done\n");
    IS("off again", J[1].state, JOINT_OFF);
    IS("calibrated", J[1].motor.valid, true);
    NEAR("pole pairs", J[1].motor.poles, bench_truth(&B[1]).poles, 0);

    say("do 2 2 0");
    run(1);
    IS("at it again", J[1].state, JOINT_CALIBRATING);
    hears("off", "ok\n");
    SAID[0] = 0;
    run(0.05);
    IS("`off` ends it", J[1].state, JOINT_OFF);
    told("calibration: joint 2 has not finished\n");
}

/* Held right after the start, while the springs still settle. */
static void early(void) {
    stand_up();
    hears("off", "ok\n");
    run(0.1);
    hears("start", "ok\n");
    run(0.02);
    hears(GO_FAR, "ok\n");
    run(0.2);
    B[2].blocked = true;
    run(0.07);
    B[2].blocked = false;
    run(5);
    told("there");
    at_far();
}

/* `clear` is what a frightened person writes. The arm does not fall by it. */
static void clear_holds(void) {
    on_the_way();
    B[1].load_torque = BEARS[1] + 3;
    B[2].blocked = true;
    run(0.5);
    told("stopped: joint 3 is held by something\n");
    B[2].blocked = false;
    run(0.5);
    const double shoulder = at(1);
    hears("clear", "ok\n");
    run(1);
    for (int i = 0; i < CAN; i++)
        IS("holds", J[i].state, JOINT_RUNNING);
    BETWEEN("the shoulder, degrees", at(1) - shoulder, -0.3, 0.3);
    hears(GO_FAR, "no: it is held: start\n");
    hears("start 1", "no: off first\n");
    hears("start", "ok\n");
    hears(GO_FAR, "ok\n");
    run(5);
    told("there");

    /* One that has let go comes back. */
    SAID[0] = 0;
    CUT[4] = true;
    run(0.1);
    told("stopped: joint 5 says nothing\n");
    hears("clear", "ok\n");
    run(0.02);
    hears("start", "no: joint 5 says nothing\n");
    IS("holds", J[1].state, JOINT_RUNNING);
    CUT[4] = false;
    run(0.1);
    hears("start", "ok\n");
    IS("holds", J[1].state, JOINT_RUNNING);
    /* Cleared, held, and the button. */
    say("watch 100");
    run(0.2);
    told("stopped: no line for too long\n");
    hears("clear", "ok\n");
    SAID[0] = 0;
    CLOSED = false;
    run(0.01);
    told("stop: pressed\n");
    IS("lets go", J[1].fault, JOINT_STOPPED);
    hears("start", "no: the stop is pressed\n");
    CLOSED = true;
    run(0.05);
    hears("start", "no: something stopped it: clear\n");
    hears("clear", "ok\n");
    IS("off", H.group.state, JOINT_GROUP_OFF);
}

/* As they leave the factory: all three are number 1, and nobody has said where their middle is. */
static void number_servos(void) {
    stand_up();
    hears("servo 4", "no: only while off\n");
    say("off");
    run(0.05);
    hears("servo 3", "no: a servo: 4, 5 or 6\n");
    hears("middle 7", "no: a servo: 4, 5 or 6\n");
    /* Three with numbers of their own are plugged in. */
    hears("servo 4", "");
    hears("start", "no: a servo is being asked\n");
    SAID[0] = 0;
    run(0.3);
    told("no: more than one servo is plugged in\n");
    CUT[3] = CUT[4] = CUT[5] = true;
    say("servo 4");
    run(0.3);
    told("no: no servo is understood: plug in one, and only one\n");
    for (int i = 0; i < HUB_SERVOS; i++)
        S[i].reg[STS_ID] = S[i].kept[STS_ID] = 1;
    for (int i = 0; i < HUB_SERVOS; i++) {
        CUT[CAN + i] = false;
        char line[16];
        snprintf(line, sizeof line, "servo %c", '4' + i);
        say(line);
        run(0.3);
        told("ok\n");
        S[i].m.angle = 0.1 + 0.05 * i;
        run(0.05);
        snprintf(line, sizeof line, "middle %c", '4' + i);
        say(line);
        run(0.3);
        told("ok\n");
        CUT[CAN + i] = true;
    }
    memset(CUT, 0, sizeof CUT);
    /* Both outlast a loss of the supply. */
    for (int i = 0; i < HUB_SERVOS; i++) {
        sts_wakes(&S[i], &STS);
        IS("its number", S[i].reg[STS_ID], CAN + 1 + i);
        IS("locked", S[i].reg[STS_LOCK], 1);
    }
    run(0.1);
    say("where");
    told(" 0.0 0.0 0.0\n");
    IS("loose", S[0].reg[STS_TORQUE], 0);
    hears("start", "ok\n");

    /* A servo that goes silent halfway, and the button. */
    say("off");
    run(0.05);
    say("middle 5");
    run(0.01);
    CUT[4] = true;
    run(0.3);
    told("no: the servo does not say what it was told: once more\n");
    CUT[4] = false;
    CLOSED = false;
    run(0.01);
    hears("middle 5", "no: the stop is pressed\n");
}

/* The longest way with 8 rad/s2 and 100 rad/s3: the way at its speed, and what start and end add. */
static void takes(const char *speed, double share) {
    stand_up();
    H.group.pace = PACE;
    if (*speed)
        hears(speed, "ok\n");
    const double way = (40 - at(0)) * M_PI / 180, fastest = 2 * share;
    const double jerk_s = fmin(8.0 / 100, sqrt(fastest / 100));
    hears("go 40 -11 40 -11 0 11", "ok\n");
    double seconds = 0;
    while (!strstr(SAID, "there") && seconds < 20)
        run(0.01), seconds += 0.01;
    BETWEEN("seconds more than they need", seconds - way / fastest - fmax(fastest / 8, jerk_s) - jerk_s, -0.1, 0.1);
}

static void slowly(void) {
    takes("speed 100", 1);
    takes("speed 50", 0.5);
    takes("", 0.1);
    BETWEEN("fastest, rad/s", FASTEST[0], 0.15, 0.3);
    hears("speed 0", "no: percent, from 1 to 100\n");
    hears("speed 101", "no: percent, from 1 to 100\n");
    hears("go 0 0 0 0 81 0", "no: joint 5 goes from -80.0 to 80.0\n");
}

/* Somebody stands across two joints: when the arm has stopped, neither goes on pressing. */
static void two_in_the_way(void) {
    on_the_way();
    B[2].blocked = true;
    run(0.01);
    B[1].blocked = true;
    run(0.6);
    told("stopped: joint 3 is held by something\n");
    for (int i = 1; i < CAN; i++)
        BETWEEN("what it still pushes, Nm", presses(i), 0, 1);
    /* Held, but not against somebody who pushes it away. */
    B[1].blocked = B[2].blocked = false;
    run(0.3);
    const double before = at(1);
    double most = 0;
    B[1].load_torque = BEARS[1] + 6;
    for (int k = 0; k < 100 && fabs(at(1) - before) < 10; k++) {
        run(0.01);
        most = fmax(most, FASTEST[1]);
    }
    BETWEEN("pushed away, degrees", fabs(at(1) - before), 10, 20);
    B[1].load_torque = BEARS[1];
    run(0.3);
    const double stays = at(1);
    run(0.5);
    BETWEEN("stays there, degrees", at(1) - stays, -0.3, 0.3);
}

/* Runs for `seconds`, and adds up by how much the joint and what it is told have moved, in degrees. */
static void walks(int i, double seconds, double *joint, double *told_to) {
    double was = at(i), goal = 180 / M_PI * (double)H.group.now[i].position;
    *joint = *told_to = 0;
    for (int k = 0; k < (int)lround(seconds / 0.002); k++) {
        run(0.002);
        *joint += fabs(at(i) - was);
        *told_to += fabs(180 / M_PI * (double)H.group.now[i].position - goal);
        was = at(i);
        goal = 180 / M_PI * (double)H.group.now[i].position;
    }
}

/* It stops with a load on it, and that changes: the spring gives back what it holds, and nothing runs away. */
static void load_changes(void) {
    static const double NEXT[] = {0, 3, -3, 7};
    for (int k = 0; k < 4; k++) {
        on_the_way();
        B[1].load_torque = BEARS[1] + 6;
        run(1.4);
        told("stopped: joint 2 is held by something\n");
        const double before = at(1);
        double joint, told_to;
        B[1].load_torque = BEARS[1] + NEXT[k];
        walks(1, 1, &joint, &told_to);
        BETWEEN("the joint moves, degrees", fabs(at(1) - before), 0, 8);
        BETWEEN("told to move no further than pushed, degrees", told_to, 0, joint);
        const double stays = at(1);
        run(1);
        BETWEEN("stays there, degrees", at(1) - stays, -0.1, 0.1);
        B[1].load_torque = BEARS[1];
    }
}

/* Pushed by 20 degrees and let go: there it stays. */
static void pushed_and_let_go(void) {
    on_the_way();
    say("watch 50");
    run(1);
    told("stopped: no line for too long\n");
    const double before = at(1);
    double joint, told_to, all = 0, all_told = 0;
    B[1].load_torque = BEARS[1] + 6;
    for (int k = 0; k < 2000 && fabs(at(1) - before) < 20; k++) {
        walks(1, 0.002, &joint, &told_to);
        all += joint;
        all_told += told_to;
    }
    BETWEEN("pushed away, degrees", fabs(at(1) - before), 20, 25);
    BETWEEN("told to move no further than pushed, degrees", all_told, 0, all);
    B[1].load_torque = BEARS[1];
    run(0.5);
    BETWEEN("stays about there, degrees", fabs(at(1) - before), 15, 25);
    const double stays = at(1);
    run(1);
    BETWEEN("and stands, degrees", at(1) - stays, -0.1, 0.1);
}

/* Somebody shoves the arm off while it stops, harder than it can hold: the shove is no weight, and nobody gets it back.
 */
static void shoved_at_the_stop(void) {
    on_the_way();
    B[1].load_inertia = 0.5;
    int left = 175;
    for (int k = 0; k < 675 && left; k++) {
        B[1].load_torque = 9; /* with what the arm itself weighs */
        run(0.002);
        left -= H.group.state == JOINT_GROUP_STOPPED;
    }
    const double before = at(1);
    B[1].load_torque = BEARS[1];
    double most = 0;
    for (int k = 0; k < 1000; k++) {
        run(0.002);
        most = fmax(most, fabs(at(1) - before));
    }
    BETWEEN("comes back, degrees", most, 0, 15);
    IS("no fault of the joint", J[1].fault, JOINT_FINE);
    const double stays = at(1);
    run(0.5);
    BETWEEN("and stands, degrees", at(1) - stays, -0.1, 0.1);
    B[1].load_inertia = 0;
}

/* What it carries all the time is not in its way. */
static void carries(void) {
    stand_up();
    for (int k = 0; k < 6; k++) { /* and up to 1 Nm of the arm itself */
        B[1].load_torque -= 1;
        run(0.3);
    }
    run(1);
    IS("holds it", H.group.state, JOINT_GROUP_ON);
    hears("go 0 -10 35 0 0 0", "ok\n");
    run(3);
    told("there\n");
    say("off");
    run(0.1);
    SAID[0] = 0;
    B[1].load_torque = BEARS[1];
}

/* What the arm needed to get going is not what it weighs: whoever is in the way right after the start does not have to
 * bear it either. */
static void in_the_way_at_the_start(void) {
    stand_up();
    B[1].load_inertia = 0.25;
    hears("go 20 25 -30 20 15 30", "ok\n");
    run(0.16);
    B[2].blocked = true;
    run(0.01);
    B[1].blocked = true;
    run(0.6);
    told("stopped: joint 2 is held by something\n");
    for (int i = 1; i < CAN; i++)
        BETWEEN("what it still pushes, Nm", presses(i), 0, 1);
    B[1].load_inertia = 0;
}

/* Something is in the way of the elbow, and none in that of the shoulder, which has the whole arm to carry: it lets
 * nobody be pressed, and does not sink meanwhile. */
static void does_not_sink(void) {
    stand_up();
    hears("go 0 0 0 0 0 0", "ok\n");
    run(2);
    B[1].load_inertia = 0.12;
    hears("go 20 25 -30 20 15 30", "ok\n");
    run(0.2);
    B[2].blocked = true;
    for (int k = 0; k < 500 && H.group.state != JOINT_GROUP_STOPPED; k++)
        run(0.002);
    told("stopped: joint 3 is held by something\n");
    run(0.23);
    BETWEEN("carries, Nm", fabs(BEARS[1]), 0.5, 3);
    const double stands = at(1);
    double most = 0;
    for (int k = 0; k < 100; k++) {
        const double was = at(1);
        run(0.01);
        most = fmax(most, fabs(at(1) - was) / 0.01);
    }
    BETWEEN("moves, degrees/s", most, 0, 1);
    BETWEEN("sinks, degrees", at(1) - stands, -0.2, 0.2);
    B[1].load_inertia = 0;
}

/* Stretched out level it is where it was sent. */
static void stands_right(void) {
    stand_up();
    hears("go 0 90 0 0 0 0", "ok\n");
    run(3);
    told("there\n");
    BETWEEN("carries, Nm", fabs(BEARS[1]), 2.9, 3.2);
    BETWEEN("the shoulder, degrees", at(1) - 90, -0.3, 0.3);
}

/* 3 Nm more than the arm weighs, as of something in its hand: it does not creep down once it has stopped. */
static void stopped_under_weight(void) {
    on_the_way();
    B[1].load_torque = BEARS[1] - 3;
    run(0.5);
    say("watch 50");
    run(0.3);
    told("stopped: no line for too long\n");
    const double before = at(1);
    run(5);
    BETWEEN("held, degrees", at(1) - before, -0.3, 0.3);
}

/* A finger between the wrist and the hand. */
static void finger_at_a_servo(void) {
    stand_up();
    hears("go 0 -20 35 -2 0 11", "ok\n");
    LOAD[0].low = LOAD[0].high = S[0].m.angle;
    run(3);
    told("stopped: joint 4 is held by something\n");
    IS("does not say there", strstr(SAID, "there") == NULL, true);
    BETWEEN("where it is told to go, steps", sts_word(&S[0], STS_GOAL) - sts_word(&S[0], STS_POSITION), -6, 6);
}

static void one_alone(void) {
    stand_up();
    WHOLE = false; /* on a bench */
    hears("off", "ok\n");
    for (int i = 1; i < HUB_JOINTS; i++)
        CUT[i] = true;
    run(0.1);
    hears("start", "no: joint 2 says nothing\n");
    hears("start 7", "no: joints from 1 to 6, or none for all\n");
    hears("start 1 x", "no: joints from 1 to 6, or none for all\n");
    hears("start 1 2", "no: joint 2 says nothing\n");
    hears("start 1", "ok\n");
    hears("go 200 0 0 0 0 0", "no: joint 1 goes from -170.0 to 170.0\n");
    hears("go 20 999 0 0 0 0", "ok\n");
    run(3);
    told("there");
    BETWEEN("at the goal, degrees", at(0) - 20, -0.4, 0.4);
    IS("the others stay off", J[1].state == JOINT_RUNNING, false);
    SAID[0] = 0;
    CLOSED = false;
    run(0.01);
    told("stopped: the stop is pressed\n");
    CLOSED = true;
    run(0.01);
    told("stop: released\n");
    SAID[0] = 0;
    CLOSED = false;
    run(0.01);
    IS("pressed while it is stopped", strcmp(SAID, "stop: pressed\n"), 0);
    hears("clear", "ok\n");
    CLOSED = true;
    run(0.01);
    SAID[0] = 0;
    CLOSED = false;
    run(0.01);
    IS("pressed while it is off", strcmp(SAID, "stop: pressed\n"), 0);
}

/* The line has cut the power of all; the hub only finds out. */
static void stop_pressed(void) {
    on_the_way();
    CLOSED = false;
    run(0.004);
    told("stopped: the stop is pressed\n");
    for (int i = 0; i < CAN; i++)
        IS("lets go", J[i].fault, JOINT_STOPPED);
    SAID[0] = 0;
    run(0.5);
    IS("says it once", SAID[0], 0);
    hears("clear", "ok\n");
    hears("start", "no: the stop is pressed\n");
    CLOSED = true;
    for (int i = 0; i < HUB_SERVOS; i++)
        sts_wakes(&S[i], &STS);
    for (int i = 0; i < HUB_SERVOS; i++)
        S[i].reg[STS_ID] = (uint8_t)(CAN + 1 + i);
    run(0.1);
    IS("nothing starts by itself", J[0].state, JOINT_OFF);
    again();
}

/* The switch opens by the monitor, stays open, and tries again only when told to. */
static void short_circuit(void) {
    on_the_way();
    SHORT = true;
    run(0.01);
    told("power: short circuit behind the switch: clear\n");
    told("stopped: no power\n");
    IS("open", SWITCH, false);
    for (int i = 0; i < CAN; i++)
        IS("lets go", J[i].fault, JOINT_STOPPED);
    run(1);
    IS("still open", SWITCH, false);
    hears("clear", "ok\n");
    run(0.01);
    IS("the short is still there", H.rail.state, RAIL_SHORTED);
    SHORT = false;
    hears("clear", "ok\n");
    run(0.05);
    IS("closed again", SWITCH, true);
}

/* A wire of the servos on ground: their converter rests until told to try again, and the big joints hold the arm. */
static void servos_short(void) {
    on_the_way();
    H.servos_mv = 7900;
    run(0.04);
    IS("a moment is no short", hub_feeds_servos(&H), true);
    H.servos_mv = 11800;
    run(0.002);
    H.servos_mv = 300;
    run(0.048);
    IS("not yet", hub_feeds_servos(&H), true);
    run(0.004);
    told("power: short circuit at the servos: clear\n");
    IS("off", hub_feeds_servos(&H), false);
    IS("the joints keep their supply", SWITCH, true);
    SAID[0] = 0;
    H.servos_mv = 0;
    run(1);
    IS("still off", hub_feeds_servos(&H), false);
    IS("says it once", strstr(SAID, "short") != NULL, false);
    hears("off", "ok\n");
    hears("start", "no: short circuit at the servos: clear\n");
    hears("clear", "ok\n");
    IS("tries again", hub_feeds_servos(&H), true);
    run(0.1);
    IS("the short is still there", hub_feeds_servos(&H), false);
    hears("clear", "ok\n");
    H.servos_mv = 11800;
    run(0.1);
    IS("works again", hub_feeds_servos(&H), true);
    /* Without 24 V there are no 12 V either, and that is no short. */
    CLOSED = false;
    H.servos_mv = 0;
    run(1);
    IS("the button is no short", hub_feeds_servos(&H), true);
}

/* A transistor that died with a short: the stop is let go, and nothing closes any more. */
static void stuck_switch(void) {
    on_the_way();
    DEAD_SHORT = true;
    CLOSED = false;
    run(2.9);
    IS("not yet", H.rail.state, RAIL_OPEN);
    CLOSED = true;
    run(0.2);
    IS("is not closed again", SWITCH, false);
    told("power: the switch does not open: pull the plug\n");
    hears("clear", "ok\n");
    hears("start", "no: the switch does not open: pull the plug\n");
    DEAD_SHORT = false;
    run(0.2);
    IS("it has opened after all", SWITCH, true);
}

static void unmeasured(void) {
    on_the_way();
    UNREAD = true;
    run(1);
    IS("an arm that is held is not dropped", SWITCH, true);
    CLOSED = false;
    run(0.3);
    told("power: nobody measures the supply\n");
    CLOSED = true;
    run(1);
    IS("open", SWITCH, false);
    UNREAD = false;
    run(0.1);
    IS("closed again", SWITCH, true);
}

static void nobody_writes(void) {
    on_the_way();
    hears("watch 200", "ok\n");
    run(0.19);
    IS("not yet", SAID[0] == 'o' && !SAID[3], true);
    run(0.02);
    told("stopped: no line for too long\n");
    hears("watch 0", "ok\n");
    again();
}

static void lines(void) {
    stand_up();
    run(0.05);
    hears("", "");
    hears("dance",
          "no: here, start, go, speed, rest, off, clear, where, power, watch, servo, middle, do, set or get\n");
    hears("starting",
          "no: here, start, go, speed, rest, off, clear, where, power, watch, servo, middle, do, set or get\n");
    hears("start now", "no: joints from 1 to 6, or none for all\n");
    hears("start", "no: it is on\n");
    hears("go 1 2 3 4 5", "no: six numbers in degrees\n");
    hears("go 1 2 3 4 5 6 7", "no: six numbers in degrees\n");
    hears("go 1 2 3 4 5 x", "no: six numbers in degrees\n");
    hears("go 1 2 3 4 5 -", "no: six numbers in degrees\n");
    hears("go 1 2 3 4 5 1.2.3", "no: six numbers in degrees\n");
    hears("go 1 2 3 4 5 1234567", "no: six numbers in degrees\n");
    hears("go 0 101 0 0 0 0", "no: joint 2 goes from -100.0 to 100.0\n");
    hears("here 0 0 0", "no: only while off\n");
    hears("get 1 0", "no: only while off\n");
    hears("0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890",
          "no: too long\n");
    hears("go -1.5   2 3 4 5 6", "ok\n");
    hears("off", "ok\n");
    run(0.05);
    hears("get 4 0", "no: a joint on CAN, a number, and what to write in hexadecimal\n");
    hears("get 1", "no: a joint on CAN, a number, and what to write in hexadecimal\n");
    hears("set 1 7 123456789", "no: a joint on CAN, a number, and what to write in hexadecimal\n");
    hears("get 1 9999", "no: joint 1 9999 refused 00000001\n");
    hears("watch -3", "no: milliseconds\n");
    hears("power", "ok supply 24.0 joints 24.0 servos 11.8\n");
    CUT[0] = true;
    say("get 1 0");
    run(0.15);
    told("no: joint 1 does not answer\n");
    /* Any bytes at all. */
    uint32_t dice = 1;
    for (int i = 0; i < 200000; i++) {
        dice = dice * 1664525 + 1013904223;
        SAID[0] = 0;
        hub_char(&H, "go 1-.9startwhereclr\n\r\xff?"[(dice >> 20) % 25]);
        hub_servo_byte(&H, (dice >> 12 & 7) == 0 ? 0xff : (uint8_t)(dice >> 24));
    }
}

/* `weigh` and six angles in rad: what the hub gives the first three joints ahead, for whoever knows better. */
static int says_what_it_weighs(char **words) {
    float angle[HUB_JOINTS], torque[HUB_JOINTS];
    for (int i = 0; i < HUB_JOINTS; i++)
        angle[i] = strtof(words[i], NULL);
    arm_weight(HUB_LINKS, HUB_JOINTS, angle, torque);
    for (int i = 0; i < HUB_JOINTS; i++)
        printf("%.5f\n", (double)torque[i]);
    return 0;
}

int main(int n, char **words) {
    if (n == 2 + HUB_JOINTS)
        return says_what_it_weighs(words + 2);
    static const struct {
        const char *name;
        void (*run)(void);
    } all[] = {
        {"moves-all", moves_all},
        {"servo-cut", servo_cut},
        {"joint-cut", joint_cut},
        {"blocked", blocked},
        {"stop", stop_pressed},
        {"nobody-writes", nobody_writes},
        {"lines", lines},
        {"short", short_circuit},
        {"servos-short", servos_short},
        {"stuck", stuck_switch},
        {"unmeasured", unmeasured},
        {"let-go", let_go},
        {"elbow", elbow_presses},
        {"one-alone", one_alone},
        {"weight", weight},
        {"calibrates", calibrates},
        {"early", early},
        {"two-in-the-way", two_in_the_way},
        {"load-changes", load_changes},
        {"let-go-of", pushed_and_let_go},
        {"shoved", shoved_at_the_stop},
        {"carries", carries},
        {"at-the-start", in_the_way_at_the_start},
        {"does-not-sink", does_not_sink},
        {"stands-right", stands_right},
        {"stopped-under-weight", stopped_under_weight},
        {"finger", finger_at_a_servo},
        {"number-servos", number_servos},
        {"slowly", slowly},
        {"clear-holds", clear_holds},
    };
    for (size_t i = 0; i < sizeof all / sizeof all[0]; i++)
        if (n < 2 || strcmp(words[1], all[i].name) == 0) {
            printf("-- %s\n", all[i].name);
            all[i].run();
        }
    return failures != 0;
}
