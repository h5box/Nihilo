/* Six joints with their motors on a bus, and `firmware/joint-group` as whoever commands them; then the same six on
 * three buses, with `firmware/joint-buses`. */
#include "bench.h"
#include "joint_beat.h"
#include "joint_buses.h"
#include "joint_group.h"
#include "joint_node.h"

enum { N = 6, TICK = 40 }; /* periods of 50 us */

static bench B[N];
static joint J[N];
static joint_node NODE[N];
static joint_group G;
static float ZERO[N];
static bool CUT[N];   /* neither hears nor is heard */
static int SLEEPS[N]; /* so many ticks its brake needs until it obeys the first word to move */
static double FASTEST[N], HARDEST[N];
static joint_can_frame WIRE[N];

/* The last ones may be servos on another bus: they go where they are told, 20 ms
 * late, and say so every fifth tick. */
static int SERVOS;
static struct {
    float at, goal;
    bool on, blocked, weak;
    joint_can_answer said;
} SERVO[N];

static double at(int i) {
    return bench_position(&B[i]) - ZERO[i];
}

static joint_group_config plan(void) {
    joint_group_config c = {.period_s = TICK * 50e-6f, .missing = 5, .patience_s = 0.2f, .joints = N};
    for (int i = 0; i < N; i++)
        c.member[i] = (joint_group_member){
            .node = (uint8_t)(i + 1),
            .low = -2,
            .high = 2,
            .limits = {2 + (float)i * 0.5f, 15, 300},
            .kp = 60,
            .kd = 1.5f,
            .torque = 6,
            .inertia = 0.0326f, /* 0.02 of the load and 5.6e-5 of the rotor times 15 squared */
            .astray = 0.12f,
        };
    return c;
}

static void power_up(int i, float place) {
    const uint64_t dice = (uint64_t)i * 77 + 1;
    bench_init(&B[i], false);
    B[i].dice = dice;
    B[i].encoder_bent = 0; /* what a calibration would have found */
    B[i].angle = place * B[i].ratio;
    for (int k = 0; k < AGES; k++)
        B[i].late[k] = B[i].angle;
    joint_config c = bench_config(&B[i]);
    c.failed = JOINT_DAMP;
    const joint_calibration truth = bench_truth(&B[i]);
    joint_node_init(&NODE[i], &J[i], &c, (uint8_t)(i + 1), NULL);
    joint_init(&J[i], &c, &truth);
}

static void answers(int i, const joint_can_frame *in) {
    joint_can_frame out;
    if (!CUT[i] && joint_node_hear(&NODE[i], in, &out))
        joint_group_hear(&G, &out);
}

static void tick(void) {
    static int ticks;
    joint_can_frame out;
    if (joint_group_tick(&G, WIRE) != N - SERVOS)
        IS("frames", 0, N - SERVOS);
    ticks++;
    for (int i = N - SERVOS; i < N; i++) {
        SERVO[i].on = G.order[i].kind == JOINT_CAN_MOVE && !SERVO[i].weak;
        SERVO[i].goal = G.order[i].position;
        if (SERVO[i].on && !SERVO[i].blocked)
            SERVO[i].at += (SERVO[i].goal - SERVO[i].at) * 0.1f;
        SERVO[i].said = (joint_can_answer){.state = SERVO[i].weak ? JOINT_FAULT
                                                    : SERVO[i].on ? JOINT_RUNNING
                                                                  : JOINT_OFF,
                                           .position = SERVO[i].at,
                                           .referenced = true,
                                           .calibrated = true};
        if (ticks % 5 == 0 && !CUT[i])
            joint_group_heard(&G, i, &SERVO[i].said);
    }
    for (int i = 0; i < N - SERVOS; i++) {
        if (SLEEPS[i] > 0) {
            SLEEPS[i] -= G.order[i].kind == JOINT_CAN_MOVE;
            J[i].settled = 0;
        }
        answers(i, &WIRE[i]);
        for (int k = 0; k < TICK; k++) {
            bench_step(&B[i], &J[i]);
            if (k % 20 == 0 && joint_node_speaks(&NODE[i], &out) && !CUT[i])
                joint_group_hear(&G, &out);
        }
        FASTEST[i] = fmax(FASTEST[i], fabs(B[i].speed / B[i].ratio));
        HARDEST[i] = fmax(HARDEST[i], fabs(B[i].torque * B[i].ratio));
    }
}

static void run(double seconds) {
    for (long n = lround(seconds / (TICK * 50e-6)); n > 0; n--) {
        joint_group_alive(&G);
        tick();
    }
}

static void references(void) {
    for (int i = 0; i < N - SERVOS; i++) {
        joint_can_frame in, out;
        joint_can_put_request(&in, (uint8_t)(i + 1), JOINT_CAN_DO, 1, JOINT_CAN_REFERENCE,
                              joint_can_bits((float)at(i)));
        IS("a reply", joint_node_hear(&NODE[i], &in, &out), true);
        IS("reference taken", out.data[0] >> 7, 0);
    }
}

static void stand_up(void) {
    const joint_group_config c = plan();
    memset(CUT, 0, sizeof CUT);
    IS("configuration", joint_group_init(&G, &c), true);
    IS("nobody has answered", joint_group_start(&G), false);
    for (int i = 0; i < N; i++)
        power_up(i, 0.1f * (float)i - 0.2f);
    run(0.08);
    IS("no references", joint_group_start(&G), false);
    references();
    run(0.02);
    /* Its zero is where its encoder has one, less than half a turn of the rotor away. */
    for (int i = 0; i < N; i++)
        ZERO[i] = (float)(bench_position(&B[i]) - (double)J[i].position);
    IS("starts", joint_group_start(&G), true);
    run(0.05);
    IS("on", G.state, JOINT_GROUP_ON);
    for (int i = 0; i < N; i++) {
        BETWEEN("stays where it was, rad", bench_position(&B[i]), 0.1 * i - 0.2 - 0.01, 0.1 * i - 0.2 + 0.01);
        FASTEST[i] = HARDEST[i] = 0;
    }
}

static const float FAR[N] = {1.5f, -1.2f, 0.4f, 1.9f, -0.5f, 0.31f};

/* Fast ones wait for slow ones, and what the limits say is what the motors do. */
static void in_step(void) {
    stand_up();
    IS("goes", joint_group_go(&G, FAR), true);
    const float seconds = G.way[0].seconds;
    double worst = 0;
    for (int i = 0; i < N; i++) {
        near("all take as long", G.way[i].seconds, seconds, 1e-4);
    }
    run(seconds - 0.02);
    IS("not there yet", joint_group_arrived(&G), false);
    run(0.04);
    IS("there", joint_group_arrived(&G), true);
    run(0.1);
    for (int i = 0; i < N; i++) {
        BETWEEN("at the goal, rad", at(i), FAR[i] - 0.006, FAR[i] + 0.006);
        BETWEEN("fastest, rad/s", FASTEST[i], 0, G.config.member[i].limits.velocity * 1.1 + 0.1);
        worst = fmax(worst, HARDEST[i]);
        IS("no fault", J[i].fault, JOINT_FINE);
    }
    /* 15 rad/s2 times the inertia is 0.49 Nm, friction and cogging 0.27. */
    BETWEEN("hardest, Nm", worst, 0.3, 1.6);

    /* A goal that comes on the way. */
    const float back[N] = {0};
    joint_group_go(&G, back);
    run(0.2);
    IS("another one", joint_group_go(&G, FAR), true);
    run(G.way[0].seconds + 0.15);
    for (int i = 0; i < N; i++)
        BETWEEN("at the last goal, rad", at(i), FAR[i] - 0.006, FAR[i] + 0.006);

    /* What cannot be. */
    float wrong[N];
    memcpy(wrong, FAR, sizeof wrong);
    wrong[4] = 2.01f;
    IS("outside", joint_group_go(&G, wrong), false);
    wrong[4] = NAN;
    IS("no number", joint_group_go(&G, wrong), false);
    IS("still there", joint_group_arrived(&G), true);
    joint_group_release(&G);
    run(0.02);
    IS("off", J[3].state, JOINT_OFF);
    IS("no goal while off", joint_group_go(&G, FAR), false);
    IS("starts again", joint_group_start(&G), true);
}

/* On the way at full speed; whatever happens, the others stand still soon and stay. */
static void on_the_way(void) {
    stand_up();
    joint_group_go(&G, FAR);
    run(G.way[0].seconds / 2);
}

static void others_rest(int but, joint_group_reason reason, int who) {
    IS("stopped", G.state, JOINT_GROUP_STOPPED);
    IS("why", G.reason, reason);
    IS("who", G.who, who);
    double before[N];
    for (int i = 0; i < N; i++)
        before[i] = at(i);
    run(0.3);
    for (int i = 0; i < N; i++) {
        if (i == but)
            continue;
        BETWEEN("held, rad", at(i) - before[i], -0.004, 0.004);
        BETWEEN("not at the goal, rad", fabs(at(i) - FAR[i]), 0.02, 9);
        IS("runs", J[i].state, JOINT_RUNNING);
    }
    IS("takes no goal", joint_group_go(&G, FAR), false);
}

static void again(void) {
    memset(CUT, 0, sizeof CUT);
    joint_group_clear(&G);
    IS("not before they have answered", joint_group_start(&G), false);
    run(0.08);
    IS("starts again", joint_group_start(&G), true);
    joint_group_go(&G, FAR);
    run(G.way[0].seconds + 0.15);
    for (int i = 0; i < N; i++)
        BETWEEN("at the goal after all, rad", at(i), FAR[i] - 0.006, FAR[i] + 0.006);
}

static void lost(void) {
    on_the_way();
    CUT[2] = true;
    run(0.35);
    IS("the lost one helps itself", J[2].fault, JOINT_SILENCE);
    others_rest(2, JOINT_GROUP_LOST, 2);
    again();
}

/* Shorter than anybody's patience. */
/* Two of them brake while they are off, and let go 44 ms after the first word. */
static void wakes_late(void) {
    stand_up();
    joint_group_release(&G);
    run(0.05);
    SLEEPS[1] = SLEEPS[4] = 22;
    IS("starts", joint_group_start(&G), true);
    IS("goes", joint_group_go(&G, FAR), true);
    run(0.03);
    IS("they sleep", J[1].state == JOINT_OFF && J[4].state == JOINT_OFF, true);
    for (int i = 0; i < N; i++)
        BETWEEN("nobody sets out without them, rad/s", FASTEST[i], 0, 0.02);
    run(3);
    IS("there", joint_group_arrived(&G), true);
    for (int i = 0; i < N; i++)
        BETWEEN("at the goal, rad", at(i) - (double)FAR[i], -0.01, 0.01);
    /* One that never comes is told, and soon. */
    joint_group_release(&G);
    run(0.05);
    SLEEPS[3] = 10000;
    IS("starts", joint_group_start(&G), true);
    run(0.09);
    IS("waits", G.state, JOINT_GROUP_ON);
    run(0.05);
    IS("stopped", G.state, JOINT_GROUP_STOPPED);
    IS("why", G.reason, JOINT_GROUP_FAILED);
    IS("who", G.who, 3);
}

static void hiccup(void) {
    on_the_way();
    CUT[2] = true;
    run(0.006);
    CUT[2] = false;
    run(G.way[0].seconds + 0.1);
    IS("nothing has happened", joint_group_arrived(&G), true);
    BETWEEN("at the goal, rad", at(2), FAR[2] - 0.006, FAR[2] + 0.006);
}

static void failed(void) {
    on_the_way();
    B[4].encoder_gone = true;
    run(0.3);
    IS("its fault", G.answer[4].fault, JOINT_ENCODER);
    others_rest(4, JOINT_GROUP_FAILED, 4);
    B[4].encoder_gone = false;
    joint_group_clear(&G);
    run(0.08);
    IS("without its reference no start", joint_group_start(&G), false);
}

static void collision(void) {
    on_the_way();
    B[0].blocked = true;
    run(0.4);
    others_rest(-1, JOINT_GROUP_ASTRAY, 0);
    /* It does not press on: 60 Nm/rad times 0.12 rad would be 7. */
    BETWEEN("what it still pushes, Nm", fabs(B[0].torque * B[0].ratio), 0, 0.6);
    BETWEEN("the most that it pushed, Nm", HARDEST[0], 0, 7);
    B[0].blocked = false;
    again();
}

static void computer_gone(void) {
    on_the_way();
    for (int k = 0; k < 200; k++)
        tick();
    others_rest(-1, JOINT_GROUP_SILENCE, 0);
    again();
}

static void drop(void) {
    on_the_way();
    joint_can_frame stop, out;
    joint_group_drop(&G, &stop);
    for (int i = 0; i < N; i++)
        IS("no answer to a stop", joint_node_hear(&NODE[i], &stop, &out), false);
    for (int i = 0; i < N; i++)
        IS("each at once", J[i].fault, JOINT_STOPPED);
    run(0.2);
    IS("why", G.reason, JOINT_GROUP_DROPPED);
    IS("takes no goal", joint_group_go(&G, FAR), false);
    for (int i = 0; i < N; i++)
        IS("stays so", J[i].fault, JOINT_STOPPED);
    again();

    /* Nothing begins to move because of a stop. */
    joint_group_release(&G);
    run(0.02);
    joint_group_drop(&G, &stop);
    run(0.2);
    for (int i = 0; i < N; i++)
        IS("off stays off", J[i].state, JOINT_OFF);
}

/* A joint whose supply fails for a moment and that has a reference as soon as it is back. */
static void comes_back(void) {
    on_the_way();
    const double was = at(1);
    power_up(1, (float)bench_position(&B[1]));
    CUT[1] = true;
    run(0.06);
    CUT[1] = false;
    joint_can_frame in, out;
    joint_can_put_request(&in, 2, JOINT_CAN_DO, 1, JOINT_CAN_REFERENCE, joint_can_bits((float)(was - 0.8)));
    joint_node_hear(&NODE[1], &in, &out);
    IS("reference taken", out.data[0] >> 7, 0);
    run(0.3);
    IS("does not jump", J[1].state, JOINT_OFF);
    BETWEEN("where it was, rad", at(1) - was, -0.01, 0.01);
    others_rest(1, JOINT_GROUP_LOST, 1);
}

/* Three joints on the bus and three servos beside them, whose bus is slower. */
static void with_servos(void) {
    SERVOS = 3;
    joint_group_config c = plan();
    c.missing = 15;
    for (int i = N - SERVOS; i < N; i++) {
        const motion_limits limits = c.member[i].limits;
        c.member[i] = (joint_group_member){.low = -2, .high = 2, .limits = limits, .astray = 0.15f};
        memset(&SERVO[i], 0, sizeof SERVO[i]);
        SERVO[i].at = 0.1f;
    }
    IS("configuration", joint_group_init(&G, &c), true);
    memset(CUT, 0, sizeof CUT);
    for (int i = 0; i < N - SERVOS; i++)
        power_up(i, 0);
    run(0.08);
    references();
    run(0.02);
    for (int i = 0; i < N - SERVOS; i++)
        ZERO[i] = (float)(bench_position(&B[i]) - (double)J[i].position);
    IS("starts", joint_group_start(&G), true);
    joint_group_go(&G, FAR);
    run(G.way[0].seconds + 0.15);
    IS("there", joint_group_arrived(&G), true);
    for (int i = 0; i < N; i++) {
        near("all take as long", G.way[i].seconds, G.way[0].seconds, 1e-4);
        const double is = i < N - SERVOS ? at(i) : (double)SERVO[i].at;
        BETWEEN("at the goal, rad", is, FAR[i] - 0.006, FAR[i] + 0.006);
    }

    const float back[N] = {0};
    for (int trouble = 0; trouble < 3; trouble++) {
        const joint_group_reason why[] = {JOINT_GROUP_LOST, JOINT_GROUP_FAILED, JOINT_GROUP_ASTRAY};
        joint_group_go(&G, trouble % 2 ? FAR : back);
        run(G.way[0].seconds / 2);
        CUT[4] = trouble == 0;
        SERVO[4].weak = trouble == 1;
        SERVO[4].blocked = trouble == 2;
        run(0.4);
        IS("stopped", G.state, JOINT_GROUP_STOPPED);
        IS("why", G.reason, why[trouble]);
        IS("who", G.who, 4);
        IS("those on the bus run", J[0].state, JOINT_RUNNING);
        IS("the other servos hold", SERVO[3].on && SERVO[5].on, true);
        IS("this one does if it is only held", SERVO[4].on, trouble == 2);
        const double rests = at(0);
        run(0.2);
        BETWEEN("at rest, rad", at(0) - rests, -0.004, 0.004);
        CUT[4] = SERVO[4].weak = SERVO[4].blocked = false;
        joint_group_clear(&G);
        IS("not before it has answered", joint_group_start(&G), false);
        run(0.08);
        IS("starts again", joint_group_start(&G), true);
    }
    SERVOS = 0;
}

static void configurations(void) {
    joint_group_config c = plan();
    IS("good", joint_group_init(&G, &c), true);
#define WRONG(what)                                                                                                    \
    c = plan();                                                                                                        \
    what;                                                                                                              \
    IS(#what, joint_group_init(&G, &c), false)
    WRONG(c.joints = 0);
    WRONG(c.joints = 9);
    WRONG(c.period_s = NAN);
    WRONG(c.missing = 0);
    WRONG(c.patience_s = 0);
    WRONG(c.member[3].node = 128);
    WRONG(c.member[3].node = 2);
    WRONG(c.member[3].high = -3);
    WRONG(c.member[5].limits.jerk = 0);
    WRONG(c.member[5].kp = -1);
    WRONG(c.member[5].astray = 0);
    WRONG(c.member[5].inertia = NAN);
}

/* ------------------------------------------------------------ several buses */

enum { BUSES = 3, EACH = N / BUSES };
static joint_buses ALL;
static uint8_t NUMBER;
static int TOO_EARLY;    /* commands that were obeyed before the beat */
static double PASSED[N]; /* s until it stood within 5 mrad of its goal */
static double CLOCK;
static double BEHIND; /* rad, the most that what a joint obeys was beside what it should have been at that beat */
static uint32_t STOPPED, STOPPED_AT;
static int DROPPED[BUSES];  /* so many beats do not arrive */
static int THINKS, THOUGHT; /* steps that it may compute in each beat, and those that it did */

/* To both joints of a bus. A bus that is cut takes three frames, as the queue of a chip does, and none of them arrives.
 */
static void put_out(int bus, int *room) {
    const joint_can_frame *f;
    while ((f = joint_buses_next(&ALL, bus)) && *room > 0) {
        const bool cut = CUT[bus * EACH];
        const joint_can_frame in = *f;
        *room -= cut;
        joint_buses_sent(&ALL, bus);
        if (in.id == JOINT_CAN_BEAT && DROPPED[bus] > 0) {
            DROPPED[bus]--;
            continue;
        }
        for (int i = bus * EACH; !cut && i < (bus + 1) * EACH; i++) {
            const float was = J[i].command.position;
            joint_can_frame out;
            if (joint_node_hear(&NODE[i], &in, &out))
                joint_buses_hear(&ALL, bus, &out);
            TOO_EARLY += in.id != JOINT_CAN_BEAT && J[i].command.position != was;
        }
    }
}

static void beat(void) {
    static int room[BUSES];
    joint_can_frame out;
    joint_buses_beat(&ALL);
    for (int bus = 0; bus < BUSES; bus++) {
        if (!CUT[bus * EACH] || joint_buses_stuck(&ALL, bus))
            room[bus] = 3;
        put_out(bus, &room[bus]);
        joint_group_alive(&ALL.bus[bus].group);
    }
    STOPPED = joint_buses_tick(&ALL, NUMBER++);
    if (STOPPED)
        STOPPED_AT = ALL.beats;
    for (int i = 0; i < N; i++)
        if (J[i].command.kind == JOINT_COMMAND_TORQUE && !CUT[i])
            BEHIND =
                fmax(BEHIND, fabs((double)(J[i].command.position - ALL.bus[i / EACH].group.now[i % EACH].position)));
    for (int bus = 0; bus < BUSES; bus++)
        put_out(bus, &room[bus]);
    for (int i = 0; i < N; i++)
        for (int k = 0; k < TICK; k++) {
            bench_step(&B[i], &J[i]);
            if (k % 20 == 0 && joint_node_speaks(&NODE[i], &out) && !CUT[i])
                joint_buses_hear(&ALL, i / EACH, &out);
        }
    for (int k = 0; k < THINKS; k++)
        THOUGHT += joint_buses_think(&ALL);
    CLOCK += TICK * 50e-6;
    for (int i = 0; i < N; i++)
        if (fabs(at(i) - FAR[i]) > 0.006)
            PASSED[i] = CLOCK;
}

static void beats(double seconds) {
    for (long n = lround(seconds / (TICK * 50e-6)); n > 0; n--)
        beat();
}

static void several_buses(void) {
    joint_group_config c[BUSES];
    const joint_group_config whole = plan();
    for (int bus = 0; bus < BUSES; bus++) {
        c[bus] = whole;
        c[bus].joints = EACH;
        for (int k = 0; k < EACH; k++)
            c[bus].member[k] = whole.member[bus * EACH + k];
    }
    memset(CUT, 0, sizeof CUT);
    IS("no bus", joint_buses_init(&ALL, c, 0), false);
    IS("too many", joint_buses_init(&ALL, c, JOINT_BUSES_MOST + 1), false);
    c[1].period_s *= 2;
    IS("two periods", joint_buses_init(&ALL, c, BUSES), false);
    c[1].period_s = c[0].period_s;
    IS("configuration", joint_buses_init(&ALL, c, BUSES), true);
    IS("nobody has answered", joint_buses_dead(&ALL, 0), true);
    for (int i = 0; i < N; i++)
        power_up(i, 0);
    beats(0.08);
    references();
    beats(0.02);
    for (int i = 0; i < N; i++)
        ZERO[i] = (float)(bench_position(&B[i]) - (double)J[i].position);

    float to[BUSES][JOINT_GROUP_MOST] = {{0}};
    for (int i = 0; i < N; i++)
        to[i / EACH][i % EACH] = FAR[i];
    IS("nobody goes while off", joint_buses_go(&ALL, (const float(*)[JOINT_GROUP_MOST])to, 0, NUMBER), 0);
    for (int bus = 0; bus < BUSES; bus++) {
        IS("answers", joint_buses_dead(&ALL, bus), false);
        IS("starts", joint_group_start(&ALL.bus[bus].group), true);
    }
    beats(0.1);

    /* Each group alone would take its own time. */
    float seconds = 0, last = 0;
    for (int i = 0; i < N; i++) {
        const float needs = joint_group_seconds(&ALL.bus[i / EACH].group, i % EACH, FAR[i]);
        seconds = fmaxf(seconds, needs);
        last = i / EACH == BUSES - 1 ? fmaxf(last, needs) : last;
    }
    BETWEEN("others are quicker, s", last, 0.1, 0.8 * (double)seconds);
    TOO_EARLY = 0;
    BEHIND = 0;
    double before[N];
    for (int i = 0; i < N; i++)
        before[i] = at(i);
    const uint8_t when = (uint8_t)(NUMBER + 20);
    IS("all go", joint_buses_go(&ALL, (const float(*)[JOINT_GROUP_MOST])to, seconds, when), 7);
    THINKS = 60;
    THOUGHT = 0;
    beats(20 * TICK * 50e-6);
    BETWEEN("computed in advance, steps", THOUGHT, 100, 1000);
    for (int i = 0; i < N; i++)
        BETWEEN("not before its number, rad", at(i) - before[i], -0.004, 0.004);
    CLOCK = 0;
    beats((double)seconds + 0.2);
    IS("commands that did not wait for the beat", TOO_EARLY, 0);
    BETWEEN("behind its way at the beat, rad", BEHIND, 0, 2e-5);
    for (int i = 0; i < N; i++) {
        NEAR("all take as long", ALL.bus[i / EACH].group.way[i % EACH].seconds, seconds, 1e-4);
        BETWEEN("there at the end and not before, s", PASSED[i], 0.8 * (double)seconds, (double)seconds + 0.05);
        BETWEEN("at the goal, rad", at(i), FAR[i] - 0.006, FAR[i] + 0.006);
    }

    /* A goal outside of the range of one bus: that one stays. */
    float wrong[BUSES][JOINT_GROUP_MOST];
    memcpy(wrong, to, sizeof wrong);
    wrong[1][0] = 2.01f;
    IS("two of three", joint_buses_go(&ALL, (const float(*)[JOINT_GROUP_MOST])wrong, 0, NUMBER), 5);

    /* A bus breaks on the way back. */
    const float back[BUSES][JOINT_GROUP_MOST] = {{0}};
    IS("all go", joint_buses_go(&ALL, back, 0, (uint8_t)(NUMBER + 1)), 7);
    beats(0.3);
    CUT[2] = CUT[3] = true;
    const uint32_t good = ALL.beats;
    beats(0.006);
    IS("a little is no matter", joint_buses_dead(&ALL, 1), false);
    STOPPED_AT = 0;
    while (!STOPPED && ALL.beats < good + 50)
        beat();
    IS("told in its beat", STOPPED, 2);
    BETWEEN("beats until then", STOPPED_AT - good, 5, 7);
    IS("when all was well", ALL.bus[1].good, good);
    IS("the others are well", ALL.bus[0].good, ALL.beats - 1);
    beats(0.05);
    IS("told once", STOPPED_AT - good < 10, true);
    IS("it is the second", joint_buses_dead(&ALL, 1), true);
    IS("not the first", joint_buses_dead(&ALL, 0), false);
    IS("not the third", joint_buses_dead(&ALL, 2), false);
    IS("stopped", ALL.bus[1].group.state, JOINT_GROUP_STOPPED);
    IS("why", ALL.bus[1].group.reason, JOINT_GROUP_LOST);
    beats(2);
    for (int bus = 0; bus < BUSES; bus += 2)
        IS("the others arrive", joint_group_arrived(&ALL.bus[bus].group), true);
    for (int i = 0; i < N; i++)
        if (!CUT[i])
            BETWEEN("the others are there, rad", at(i), -0.006, 0.006);
    IS("the lost ones help themselves", J[2].fault == JOINT_SILENCE && J[3].fault == JOINT_SILENCE, true);

    /* Whole again: nothing moves before somebody starts it. */
    CUT[2] = CUT[3] = false;
    beats(0.1);
    IS("waits for somebody", ALL.bus[1].group.state, JOINT_GROUP_STOPPED);
    IS("who asks them again", joint_buses_dead(&ALL, 1), true);
    joint_group_clear(&ALL.bus[1].group);
    beats(0.08);
    IS("alive", joint_buses_dead(&ALL, 1), false);
    IS("starts again", joint_group_start(&ALL.bus[1].group), true);
    IS("all go", joint_buses_go(&ALL, back, 0, (uint8_t)(NUMBER + 1)), 7);
    beats(3);
    for (int i = 0; i < N; i++)
        BETWEEN("all are there, rad", at(i), -0.006, 0.006);
}

/* The frame of the beat gets lost, on one bus of three, while all are on their way at full speed. */
static void lost_beats(void) {
    static const int COUNT[] = {1, 10, 60};
    float to[2][BUSES][JOINT_GROUP_MOST] = {{{0}}};
    for (int i = 0; i < N; i++)
        to[0][i / EACH][i % EACH] = FAR[i];
    several_buses();
    for (int k = 0; k < 3; k++) {
        IS("all go", joint_buses_go(&ALL, (const float(*)[JOINT_GROUP_MOST])to[k % 2], 0, (uint8_t)(NUMBER + 1)), 7);
        beats(0.3);
        STOPPED_AT = 0;
        BEHIND = 0;
        DROPPED[1] = COUNT[k];
        beats((COUNT[k] + 2) * TICK * 50e-6);
        BETWEEN("behind meanwhile, rad", BEHIND, COUNT[k] * 1e-3, COUNT[k] * 8e-3);
        if (k == 2)
            break;
        IS("no fault", J[2].fault == JOINT_FINE && J[3].fault == JOINT_FINE, true);
        BEHIND = 0;
        beats(2);
        BETWEEN("with the next beat it is on its way again, rad", BEHIND, 0, 2e-5);
        IS("nobody has stopped", STOPPED_AT, 0);
        for (int i = 0; i < N; i++)
            BETWEEN("at the goal, rad", at(i) - (double)to[k % 2][i / EACH][i % EACH], -0.006, 0.006);
    }
    /* Longer than the patience of a joint, 0.1 s: they answer, and what they answer is that they have heard nothing. */
    beats(1);
    IS("silence", J[2].fault == JOINT_SILENCE && J[3].fault == JOINT_SILENCE, true);
    IS("stopped", ALL.bus[1].group.state, JOINT_GROUP_STOPPED);
    IS("the cable is whole", joint_buses_dead(&ALL, 1), false);
    IS("the first goes on", joint_group_arrived(&ALL.bus[0].group), true);
    IS("the third goes on", joint_group_arrived(&ALL.bus[2].group), true);
}

/* What a held command is worth: one beat, its own. */
static void held(void) {
    stand_up();
    joint_can_frame in, out;
    joint_can_command c = {.kind = JOINT_CAN_HELD, .counter = 9, .position = 0.5f, .kp = 1, .kd = 1, .limit = 1};
    uint8_t counter;
#define SAY(what)                                                                                                      \
    do {                                                                                                               \
        what;                                                                                                          \
        IS("answered unless it is a beat", joint_node_hear(&NODE[0], &in, &out), in.id != JOINT_CAN_BEAT);             \
    } while (0)
    SAY(joint_can_put_command(&in, 1, &c));
    SAY(joint_can_put_beat(&in, 8));
    IS("of another beat", J[0].command.position != 0.5f, true);
    SAY(joint_can_put_beat(&in, 9));
    IS("it is gone", J[0].command.position != 0.5f, true);
    c.counter = 10;
    SAY(joint_can_put_command(&in, 1, &c));
    SAY(joint_can_put_beat(&in, 10));
    IS("obeyed", J[0].command.position == 0.5f, true);
    /* The same beat again is silence. */
    for (int k = 0; k < 2100; k++) {
        bench_step(&B[0], &J[0]);
        if (k % 40 == 0)
            SAY(joint_can_put_beat(&in, 10));
    }
    IS("silence", J[0].fault, JOINT_SILENCE);
    joint_can_put_beat(&in, 25);
    IS("four bits", joint_can_get_beat(&in, &counter) && counter == 9, true);
    in.length = 1;
    IS("too short", joint_can_get_beat(&in, &counter), false);
}

/* Two clocks of microseconds that run apart, each asked at its own moments, and a wire between them. */
static struct {
    joint_beat a, b;
    double t, slow, bias; /* us; the second clock: slow * t + bias */
    bool cut;
    double beat_a, beat_b, worst; /* us between the beats of both */
    double shortest, longest;     /* of the second one's periods */
    uint64_t dice;
} TWO;

static double throw(void) {
    TWO.dice = TWO.dice * 6364136223846793005u + 1442695040888963407u;
    return (double)(TWO.dice >> 11) / 9007199254740992.0;
}

static void play(double us) {
    static double next_a, next_b;
    TWO.worst = TWO.longest = 0;
    TWO.shortest = 1e9;
    if (TWO.t == 0)
        next_a = next_b = 0;
    for (const double end = TWO.t + us; TWO.t < end;) {
        TWO.t = fmin(next_a, next_b);
        const uint32_t now_a = (uint32_t)(uint64_t)TWO.t, now_b = (uint32_t)(uint64_t)(TWO.slow * TWO.t + TWO.bias);
        if (next_a <= next_b) {
            if (joint_beat_due(&TWO.a, now_a, false))
                TWO.beat_a = TWO.t;
            next_a += 1 + 9 * throw();
            continue;
        }
        if (joint_beat_due(&TWO.b, now_b, !TWO.cut && joint_beat_line(&TWO.a, now_a))) {
            const double off = fmod(TWO.t - TWO.beat_a, 2000), period = TWO.t - TWO.beat_b;
            TWO.worst = fmax(TWO.worst, fmin(off, 2000 - off));
            TWO.shortest = fmin(TWO.shortest, period);
            TWO.longest = fmax(TWO.longest, period);
            TWO.beat_b = TWO.t;
        }
        next_b += 1 + 9 * throw();
    }
}

static void one_time(void) {
    for (int k = 0; k < 40; k++) {
        TWO.dice = (uint64_t)k * 97 + 5;
        TWO.t = TWO.beat_a = TWO.beat_b = 0;
        TWO.cut = false;
        /* Crystals are 50 millionths off at most; and the clocks pass through 0. */
        TWO.slow = 1 + (k % 2 ? 1e-4 : -1e-4);
        TWO.bias = k % 3 ? throw() * 1e6 : 4294967296.0 - 1e5;
        joint_beat_init(&TWO.a, 2000, true);
        joint_beat_init(&TWO.b, 2000, false);
        IS("alone at first", TWO.b.alone, true);
        play(400e3);
        IS("in step after 0.4 s", TWO.b.alone, false);
        play(600e3);
        IS("in step", TWO.b.alone, false);
        BETWEEN("the beats lie apart, us", TWO.worst, 0, 20);
        BETWEEN("shortest period, us", TWO.shortest, 1980, 2000);
        BETWEEN("longest, us", TWO.longest, 2000, 2020);
        play(500);
        IS("the same number", (uint8_t)(TWO.a.number - TWO.b.number) <= 1, true);

        TWO.cut = true;
        play(9e3);
        IS("it is told", TWO.b.alone, true);
        play(2e6);
        BETWEEN("on its own, us", TWO.shortest, 1980, 2000);
        BETWEEN("on its own, us", TWO.longest, 2000, 2020);
        BETWEEN("away by what the clocks are, us", TWO.worst, 100, 300);
        TWO.cut = false;
        play(100e3);
        IS("in step again", TWO.b.alone, false);
        BETWEEN("no step on the way, us", TWO.shortest, 1960, 2000);
        BETWEEN("no step on the way, us", TWO.longest, 2000, 2075);
        play(600e3);
        BETWEEN("the beats lie apart, us", TWO.worst, 0, 20);
    }
    /* A wire that is stuck, high or low, is no beat. */
    for (int level = 0; level < 2; level++) {
        joint_beat_init(&TWO.b, 2000, false);
        int count = 0;
        for (uint32_t now = 0; now < 100000; now += 7)
            count += joint_beat_due(&TWO.b, now, level);
        IS("alone", TWO.b.alone, true);
        BETWEEN("beats all the same", count, 49, 51);
    }
}

int main(int n, char **words) {
    static const struct {
        const char *name;
        void (*run)(void);
    } all[] = {
        {"in-step", in_step},
        {"lost", lost},
        {"wakes-late", wakes_late},
        {"hiccup", hiccup},
        {"failed", failed},
        {"collision", collision},
        {"computer-gone", computer_gone},
        {"drop", drop},
        {"comes-back", comes_back},
        {"with-servos", with_servos},
        {"configurations", configurations},
        {"several-buses", several_buses},
        {"lost-beats", lost_beats},
        {"held", held},
        {"one-time", one_time},
    };
    for (size_t i = 0; i < sizeof all / sizeof all[0]; i++)
        if (n < 2 || strcmp(words[1], all[i].name) == 0) {
            printf("-- %s\n", all[i].name);
            all[i].run();
        }
    return failures != 0;
}
