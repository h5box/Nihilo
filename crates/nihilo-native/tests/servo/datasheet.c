/* The servo against its datasheets, the examples printed in the manual of its protocol, and what
 * its memory table says. "A" is the servo for 12 V, "B" the one for 7.4 V. */
#include <stdio.h>
#include <stdlib.h>

#include "sts.h"

#include "kinds.h"

#define CHECK(ok) ((ok) ? (void)0 : fail(#ok, __LINE__))
#define NEAR(value, want, error) near((value), (want), (error), #value, __LINE__)

static void fail(const char *what, int line) {
    fprintf(stderr, "datasheet.c:%d: %s\n", line, what);
    exit(1);
}

static void near(double value, double want, double error, const char *what, int line) {
    printf("%-44s %8.4f, wanted %g +- %g\n", what, value, want, error);
    if (!(fabs(value - want) <= error))
        fail(what, line);
}

static const shaft_load FREE = {.low = -1e6, .high = 1e6};
static const shaft_load BLOCKED = {.low = 0, .high = 0};
#define KG_CM 0.0980665

typedef struct bench {
    sts s;
    const sts_kind *k;
    shaft_load load;
    double volts, air, amps;
    uint64_t now;
    sts_answer a;
} bench;

static bench fresh(int kind) {
    static const double volts[] = {12, 7.4};
    bench b = {.k = &KINDS[kind], .load = FREE, .volts = volts[kind], .air = 25};
    sts_start(&b.s, b.k, b.air);
    return b;
}

static void run(bench *b, int ms) {
    for (; ms > 0; ms--) {
        b->amps = sts_tick(&b->s, b->k, b->volts, &b->load, b->air);
        b->now += STS_TICK;
    }
}

/* Sends a packet as it is printed; returns the bytes of the answer the same way. */
static const char *say(bench *b, const char *hex) {
    static char out[3 * STS_PACKET + 1];
    bool answered = false;
    for (char *end; *hex; hex = end) {
        answered |= sts_hear(&b->s, b->k, (uint8_t)strtoul(hex, &end, 16), b->now, &b->a);
        b->now += 10000000;
    }
    out[0] = 0;
    for (int i = 0; answered && i < b->a.length; i++)
        sprintf(out + 3 * i, i + 1 < b->a.length ? "%02X " : "%02X", b->a.bytes[i]);
    return out;
}

static void put(bench *b, int at, int bytes, uint32_t value) {
    uint8_t data[2] = {(uint8_t)value, (uint8_t)(value >> 8)};
    sts_write(&b->s, at, data, bytes);
}

static int32_t get(bench *b, int at) {
    sts_measure(&b->s);
    return (int32_t)sts_word(&b->s, at);
}

static int byte(bench *b, int at) {
    sts_measure(&b->s);
    return b->s.reg[at];
}

/* ------------------------------------------------------------------ motor */

static void flat_out(bench *b) {
    put(b, STS_MODE, 1, MODE_PWM);
    put(b, STS_TORQUE, 1, 1);
    put(b, STS_GOAL_PWM, 2, 1000);
}

/* Datasheets: speed and current without load, stall, rated load and the current at it. `gear` was
 * taken from the stall torque, all else is a prediction. */
static void motor_is_the_one_of_the_datasheet(void) {
    static const struct {
        double rpm, idle_amps, stall, stall_amps, rated, rated_amps;
    } sheet[] = {{45, 0.18, 30, 2.7, 10, 0.9}, {52, 0.15, 19.5, 2.5, 5, 0.65}};
    for (int i = 0; i < 2; i++) {
        bench b = fresh(i);
        flat_out(&b);
        run(&b, 1000);
        NEAR(b.s.m.speed * 60 / 6.2831853, sheet[i].rpm, sheet[i].rpm * 0.05);
        NEAR(b.amps, sheet[i].idle_amps, 0.04);

        /* What the shaft can just not lift. */
        double low = 0, high = 10;
        while (high - low > 1e-3) {
            bench s = fresh(i);
            s.load.torque = -(low + high) / 2;
            s.load.low = 0;
            flat_out(&s);
            run(&s, 50);
            if (s.s.m.angle > 0)
                low = -s.load.torque;
            else
                high = -s.load.torque;
        }
        NEAR(low / KG_CM, sheet[i].stall, sheet[i].stall * 0.03);

        bench s = fresh(i);
        s.load = BLOCKED;
        flat_out(&s);
        run(&s, 20);
        NEAR(s.s.m.amps, sheet[i].stall_amps, sheet[i].stall_amps * 0.2);

        bench r = fresh(i);
        r.load.torque = -sheet[i].rated * KG_CM;
        flat_out(&r);
        run(&r, 500);
        /* At full speed; which one the datasheet means it does not say. */
        printf("rated load: %.2f A, datasheet %.2f A\n", r.s.m.amps, sheet[i].rated_amps);
        NEAR(r.s.m.amps, sheet[i].rated_amps, sheet[i].rated_amps * 0.25);
    }
}

/* Without torque an arm sinks once its weight overcomes the friction, and not before. */
static void gears_can_be_driven_from_outside(void) {
    bench b = fresh(0);
    const motor_kind *k = &KINDS[0].motor;
    double least = (k->friction + k->still) / (1 - k->by_load - k->still_by_load);
    b.load.torque = 0.95 * least;
    run(&b, 200);
    CHECK(b.s.m.speed == 0);
    b.load.torque = 1.05 * least;
    run(&b, 200);
    CHECK(b.s.m.speed > 0);
    CHECK(b.s.m.amps == 0);
}

/* The shaft works its speed out by itself, and of one that stands it may leave the last digit, with the wrong sign. */
static void a_trace_of_speed_holds_nothing(void) {
    static const double left[] = {0, 1e-300, -1e-300, 1e-15, -1e-15, 1e-6, -1e-6};
    double first = 0;
    for (int i = 0; i < 7; i++) {
        bench b = fresh(0);
        flat_out(&b);
        for (int k = 0; k < 20; k++) {
            /* What sts3215.c is told of a shaft that stands. */
            if (fabs(b.s.m.speed) < 1e-5)
                b.s.m.speed = left[i];
            run(&b, 1);
        }
        first = i == 0 ? b.s.m.speed : first;
        CHECK(first > 1);
        NEAR(b.s.m.speed, first, 1e-3);
    }
}

/* What the battery gives is heat, friction or work, and nothing else. */
static void energy_does_not_come_from_nowhere(void) {
    bench b = fresh(0);
    b.load.inertia = 0.05;
    double in = 0, heat = 0, dry = 0;
    put(&b, STS_GOAL, 2, 3500);
    for (int i = 0; i < 1500; i++) {
        double before = b.s.m.speed;
        run(&b, 1);
        in += (b.amps - KINDS[0].idle_amps) * b.volts * 1e-3;
        heat += b.s.m.amps * b.s.m.amps * motor_ohms(&KINDS[0].motor, &b.s.m) * 1e-3;
        double mean = (before + b.s.m.speed) / 2;
        dry += motor_friction(&KINDS[0].motor, KINDS[0].motor.kt * b.s.m.amps, 0, mean) * fabs(mean) * 1e-3;
        dry += KINDS[0].motor.viscous * mean * mean * 1e-3;
    }
    printf("in %.3f J, heat %.3f J, friction %.3f J\n", in, heat, dry);
    CHECK(b.s.m.speed == 0 && in > heat + dry);
    CHECK(in < 1.5 * (heat + dry) + 0.5 * 0.1 * 25);
}

/* --------------------------------------------------------------- packets */

/* Examples 1 to 7 of the manual, where they are printed. In example 4 it leaves out a byte that
 * its own length and checksum count; it is put back here. */
static void obeys_the_examples_of_the_manual(void) {
    bench b = fresh(0);
    CHECK(!strcmp(say(&b, "FF FF 01 02 01 FB"), "FF FF 01 02 00 FC"));
    b.s.m.angle = (1304 - 2048) * STS_RADIANS;
    sts_hold(&b.s);
    CHECK(!strcmp(say(&b, "FF FF 01 04 02 38 02 BE"), "FF FF 01 04 00 18 05 DD"));

    b.s.reg[STS_ID] = 9;
    CHECK(!*say(&b, "FF FF FE 04 03 05 01 F4"));
    CHECK(b.s.reg[STS_ID] == 1);

    CHECK(!strcmp(say(&b, "FF FF 01 09 03 2A 00 08 00 00 E8 03 D5"), "FF FF 01 02 00 FC"));
    run(&b, 500); /* 744 steps at 1000 steps/s: under way */
    NEAR(b.s.m.speed / STS_RADIANS, 1000, 30);
    CHECK(byte(&b, STS_MOVING) == 1);
    run(&b, 600);
    NEAR(get(&b, STS_POSITION), 2048, 6);
    CHECK(byte(&b, STS_MOVING) == 0);

    b.s.m.angle = 0.5;
    sts_hold(&b.s);
    CHECK(!strcmp(say(&b, "FF FF 01 09 04 2A 00 08 00 00 E8 03 D4"), "FF FF 01 02 00 FC"));
    run(&b, 500);
    NEAR(b.s.m.angle, 0.5, 1e-9);
    CHECK(byte(&b, STS_WAITING) == 1);
    CHECK(!*say(&b, "FF FF FE 02 05 FA"));
    run(&b, 1000);
    NEAR(b.s.m.angle, 0, 0.01);
    CHECK(byte(&b, STS_WAITING) == 0);

    static const char all[] = "FF FF FE 20 83 2A 06 01 00 08 00 00 E8 03 02 00 08 00 00 E8 03 03 00 08 "
                              "00 00 E8 03 04 00 08 00 00 E8 03 58";
    for (int id = 1; id <= 5; id++) {
        bench c = fresh(0);
        c.s.reg[STS_ID] = (uint8_t)id;
        CHECK(!*say(&c, all));
        CHECK(sts_word(&c.s, STS_GOAL_SPEED) == (id < 5 ? 1000 : 0));
    }
}

static void ignores_what_is_not_for_it(void) {
    bench b = fresh(0);
    CHECK(!*say(&b, "FF FF 02 02 01 FA"));                                /* another number */
    CHECK(!*say(&b, "FF FF 01 02 01 FC"));                                /* wrong sum */
    CHECK(!*say(&b, "00 55 FF 01 02 01"));                                /* no head */
    CHECK(!strcmp(say(&b, "FF FF FF 01 02 01 FB"), "FF FF 01 02 00 FC")); /* noise in front */
    CHECK(!*say(&b, "FF FF 01 09 03 2A 00"));                             /* cut short .. */
    b.now += 2 * STS_GAP;                                                 /* .. */
    CHECK(!strcmp(say(&b, "FF FF 01 02 01 FB"), "FF FF 01 02 00 FC"));    /* .. and forgotten */
    CHECK(!*say(&b, "FF FF 01 02 77 85"));                                /* no such instruction */
    say(&b, "FF FF 01 04 03 38 07 B8");                                   /* cannot be written */
    CHECK(get(&b, STS_POSITION) == 2048);
}

/* Three servos are asked at once and answer one after the other. */
static void answers_in_its_turn(void) {
    uint64_t end = 0;
    for (int id = 1; id <= 3; id++) {
        bench b = fresh(0);
        b.s.reg[STS_ID] = (uint8_t)id;
        b.s.reg[STS_RETURN_DELAY] = 10;
        say(&b, "FF FF FE 07 82 38 02 01 02 03 38");
        CHECK(b.a.length == 8 && b.a.bytes[2] == id);
        CHECK(b.a.after == end + 20000000);
        end = b.a.after + 80000000;
    }
}

/* Whoever asks has to let the wire go before the answer begins, whatever the servo is told. */
static void never_answers_without_a_pause(void) {
    static const char *const asks[] = {"FF FF 01 02 01 FB", "FF FF 01 04 02 38 02 BE", "FF FF FE 05 82 38 02 01 3F"};
    for (int i = 0; i < 3; i++) {
        bench b = fresh(0);
        CHECK(!strcmp(say(&b, "FF FF 01 04 03 07 00 F0"), "FF FF 01 02 00 FC"));
        CHECK(byte(&b, STS_RETURN_DELAY) == 0);
        CHECK(*say(&b, asks[i]));
        CHECK(b.a.after == 2000000);
    }
}

static void another_number_counts_after_the_answer(void) {
    bench b = fresh(0);
    CHECK(!strcmp(say(&b, "FF FF 01 04 03 05 07 EB"), "FF FF 01 02 00 FC"));
    CHECK(!strcmp(say(&b, "FF FF 07 02 01 F5"), "FF FF 07 02 00 F6"));
    CHECK(sts_baud(&b.s) == 1000000);
    say(&b, "FF FF 07 04 03 06 04 E7");
    CHECK(sts_baud(&b.s) == 115200);
}

/* ------------------------------------------------------------- registers */

static void the_middle_can_be_anywhere(void) {
    bench b = fresh(0);
    b.s.m.angle = 1.2;
    sts_hold(&b.s);
    put(&b, STS_TORQUE, 1, 128);
    CHECK(get(&b, STS_POSITION) == 2048 && b.s.reg[STS_TORQUE] == 0);
    /* Bit 11 is the sign: position = encoder - offset. */
    bench c = fresh(0);
    put(&c, STS_OFFSET, 2, 0x800 | 100);
    CHECK(get(&c, STS_POSITION) == 2148);
    put(&c, STS_OFFSET, 2, 100);
    CHECK(get(&c, STS_POSITION) == 1948);
    /* The table that Waveshare has on its pages since: 4096..6143 are 2048..4095, 6144..8191 are -2048..-4095. */
    put(&c, STS_OFFSET, 2, 4096 + 100);
    CHECK(get(&c, STS_POSITION) == ((2048 - 2148) & 4095));
    put(&c, STS_OFFSET, 2, 6144 + 100);
    CHECK(get(&c, STS_POSITION) == ((2048 + 2148) & 4095));
}

/* [M]: behind the open lock the registers in front of 40 outlast a loss of supply, the others never do. */
static void keeps_its_settings(void) {
    bench b = fresh(0);
    put(&b, STS_P, 1, 16);
    put(&b, STS_LOCK, 1, 0);
    put(&b, STS_MAX_ANGLE, 2, 2500);
    put(&b, STS_ID, 1, 9);
    put(&b, STS_TORQUE, 1, 1);
    b.s.m.angle = 0.5;
    sts_wakes(&b.s, b.k);
    CHECK(b.s.reg[STS_ID] == 9 && get(&b, STS_MAX_ANGLE) == 2500);
    CHECK(b.s.reg[STS_P] == 32 && b.s.reg[STS_TORQUE] == 0 && b.s.reg[STS_LOCK] == 1);
    CHECK(get(&b, STS_POSITION) == 2048 + 326); /* 0.5 rad; and it stays there */
    run(&b, 100);
    CHECK(get(&b, STS_POSITION) == 2048 + 326);
}

/* BAM read 0, 50 and 1 in the registers 41, 85 and 86 of servos as they come: 7.67 rad/s2. */
static void starts_as_gently_as_the_factory_wants(void) {
    bench b = fresh(0);
    put(&b, STS_GOAL, 2, 4000);
    put(&b, STS_TORQUE, 1, 1);
    const double from = b.s.m.angle;
    run(&b, 400);
    const double slow = b.s.m.angle - from;
    NEAR(slow, 7.67 * 0.4 * 0.4 / 2, 0.12); /* the shaft lags behind the inner goal */
    b = fresh(0);
    put(&b, STS_MAX_ACCELERATION, 1, 254);
    put(&b, STS_GOAL, 2, 4000);
    put(&b, STS_TORQUE, 1, 1);
    run(&b, 400);
    CHECK(b.s.m.angle - from > 2 * slow);
}

static void stays_within_its_limits(void) {
    bench b = fresh(0);
    put(&b, STS_MAX_ANGLE, 2, 2500);
    put(&b, STS_GOAL, 2, 4000);
    run(&b, 1500);
    NEAR(get(&b, STS_POSITION), 2500, 6);
}

/* Bit 4 of the phase: a joint turned past the zero stands a turn away until RESET. */
static void counts_turns_when_told(void) {
    bench b = fresh(0);
    b.s.m.angle = 2100 * STS_RADIANS;
    CHECK(get(&b, STS_POSITION) == 2048 + 2100 - 4096);
    b.s.reg[STS_PHASE] |= PHASE_FULL_ANGLE;
    CHECK(get(&b, STS_POSITION) == 2048 + 2100);
    CHECK(!strcmp(say(&b, "FF FF 01 02 0A F2"), "FF FF 01 02 00 FC"));
    CHECK(get(&b, STS_POSITION) == 2048 + 2100 - 4096);
}

static void torque_switch(void) {
    bench b = fresh(0);
    b.load.torque = 1;
    run(&b, 100);
    CHECK(b.s.m.speed > 0);
    double here = b.s.m.angle;
    put(&b, STS_TORQUE, 1, 1); /* holds where it is */
    run(&b, 500);
    CHECK(b.s.m.speed == 0 && b.s.m.angle - here < 0.2);
    put(&b, STS_TORQUE, 1, 0);
    run(&b, 500);
    CHECK(b.s.m.speed > 0);
}

/* "speed closed loop: maintained under load"; "open loop: slows down". */
static void turns_as_a_wheel(void) {
    double speed[2][2];
    for (int open = 0; open < 2; open++)
        for (int loaded = 0; loaded < 2; loaded++) {
            bench b = fresh(0);
            put(&b, STS_MODE, 1, open ? MODE_PWM : MODE_SPEED);
            put(&b, STS_TORQUE, 1, 1);
            put(&b, STS_GOAL_SPEED, 2, 1500);
            put(&b, STS_GOAL_PWM, 2, 500);
            b.load.torque = loaded ? -0.5 : 0;
            run(&b, 1000);
            speed[open][loaded] = b.s.m.speed / STS_RADIANS;
        }
    NEAR(speed[0][0], 1500, 15);
    NEAR(speed[0][1], 1500, 15);
    CHECK(speed[1][1] < 0.85 * speed[1][0]);
    bench b = fresh(0);
    put(&b, STS_MODE, 1, MODE_SPEED);
    put(&b, STS_TORQUE, 1, 1);
    put(&b, STS_GOAL_SPEED, 2, 0x8000 | 1000);
    run(&b, 1000);
    NEAR(b.s.m.speed / STS_RADIANS, -1000, 10);
    CHECK(get(&b, STS_SPEED) & 0x8000);
}

static void moves_by_steps(void) {
    bench b = fresh(0);
    put(&b, STS_MODE, 1, MODE_STEP);
    for (int i = 0; i < 3; i++) {
        put(&b, STS_GOAL, 2, 2000);
        run(&b, 1500); /* 1.26 s at the 5000 steps/s2 that the factory allows */
    }
    NEAR(b.s.m.angle / STS_RADIANS, 6000, 6);
}

/* ------------------------------------------------------------ protection */

/* "blocked at more than 80 % for 2 s"; then a fifth of the torque, until a new goal comes. */
static void gives_in_when_blocked(void) {
    bench b = fresh(0);
    put(&b, STS_MAX_ACCELERATION, 1, 254); /* it wants the whole torque at once */
    b.load.high = 0.1;
    put(&b, STS_GOAL, 2, 3000);
    run(&b, 1900);
    CHECK(byte(&b, STS_STATUS) == 0 && b.s.duty > 0.8);
    run(&b, 300);
    CHECK(byte(&b, STS_STATUS) == STS_OVERLOADED);
    NEAR(b.s.duty, 0.2, 1e-9);
    CHECK(!strcmp(say(&b, "FF FF 01 02 01 FB"), "FF FF 01 02 20 DC"));
    b.load.high = 1e6;
    put(&b, STS_GOAL, 2, 3000);
    run(&b, 1500);
    CHECK(byte(&b, STS_STATUS) == 0);
    NEAR(get(&b, STS_POSITION), 3000, 6);
}

static void goes_soft_at_too_much_current(void) {
    bench b = fresh(0);
    put(&b, STS_MAX_ACCELERATION, 1, 254);
    b.load.high = 0.1;
    put(&b, STS_PROTECT_AMPS, 2, 300); /* 1.95 A */
    put(&b, STS_OVERLOAD, 1, 254);
    put(&b, STS_GOAL, 2, 3000);
    run(&b, 2300);
    CHECK(byte(&b, STS_STATUS) == STS_OVERCURRENT && b.s.m.amps == 0);
}

static void goes_soft_when_hot(void) {
    bench b = fresh(0);
    put(&b, STS_GOAL, 2, 2500);
    run(&b, 1000);
    CHECK(b.s.reg[STS_TORQUE] == 1);
    b.air = 90;
    run(&b, 900000);
    CHECK(byte(&b, STS_STATUS) == STS_HOT && byte(&b, STS_TEMPERATURE) > 70);
    b.load.torque = 1;
    run(&b, 100);
    CHECK(b.s.m.speed > 0);
}

/* Bit 0 is not among what takes the torque away, as it leaves the factory: it only says so. */
static void tells_of_a_wrong_voltage(void) {
    bench b = fresh(0);
    b.volts = 14.5;
    run(&b, 10);
    CHECK(byte(&b, STS_STATUS) == STS_BAD_VOLTS && byte(&b, STS_VOLTS) == 145);
    put(&b, STS_UNLOAD, 1, 0x2d);
    put(&b, STS_GOAL, 2, 3000);
    run(&b, 100);
    CHECK(b.s.m.amps == 0);
    b.volts = 12;
    run(&b, 10);
    CHECK(byte(&b, STS_STATUS) == 0);
}

int main(void) {
    motor_is_the_one_of_the_datasheet();
    gears_can_be_driven_from_outside();
    a_trace_of_speed_holds_nothing();
    energy_does_not_come_from_nowhere();
    obeys_the_examples_of_the_manual();
    ignores_what_is_not_for_it();
    answers_in_its_turn();
    never_answers_without_a_pause();
    another_number_counts_after_the_answer();
    the_middle_can_be_anywhere();
    keeps_its_settings();
    starts_as_gently_as_the_factory_wants();
    stays_within_its_limits();
    counts_turns_when_told();
    torque_switch();
    turns_as_a_wheel();
    moves_by_steps();
    gives_in_when_blocked();
    goes_soft_at_too_much_current();
    goes_soft_when_hot();
    tells_of_a_wrong_voltage();
    return 0;
}
