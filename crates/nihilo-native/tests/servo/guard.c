/* The firmware of examples/arm-driver without its board: guard.c between a computer that this
 * program plays and simulated servos on one wire. Time is that of the wire. */
#include <stdio.h>
#include <stdlib.h>

#include "guard.h"
#include "sts.h"

#include "kinds.h"

#define CHECK(ok) ((ok) ? (void)0 : fail(#ok, __LINE__))

enum { MOST = 8 };
#define US 1000000ull
#define DEGREES(s) ((s).m.angle * 180 / 3.14159265358979)

typedef struct {
    sts s;
    shaft_load load;
    uint8_t id;
    double air;
    bool cut;
    uint8_t most_volts, max_torque; /* what stands in its registers 14 and 16, if not 0 */
    sts_answer a;
    uint64_t due; /* of its first byte */
} servo;

static servo servos[MOST];
static int count;
static uint64_t now, ticked;
static bool rail, stop_ok, usb;
static double volts, amps;
static double most_amps; /* above this the supply falls to 1 V for 0.2 s; 0: it bears all */
static uint64_t down_until;
static bool stuck; /* the switch of the board conducts whatever it is told */
static bool two, armed, contact,
    dead;                    /* the second switch of a board that has one, its contact in the button, a short */
static double fastest[MOST]; /* rad/s */
static guard g;
static uint8_t inbox[1 << 16];
static size_t received;
static uint64_t supplied, cut_at;
static uint8_t raw[1 << 16]; /* what went over the bus from the guard */
static size_t sent;

static void fail(const char *what, int line) {
    fprintf(stderr, "tests/servo/guard.c:%d: %s (state %d, why %d, servo %d, %.3f s, %.2f A)\n", line, what, g.state,
            g.why, g.who, (double)now * 1e-12, amps);
    exit(1);
}

/* ------------------------------------------------------------ the world */

static double supply(void) {
    return now < down_until ? 1 : volts;
}

static void tick(void) {
    const double v = supply();
    amps = 0;
    for (int i = 0; i < count; i++) {
        servo *s = &servos[i];
        if ((rail || stuck) && v > 4)
            amps += sts_tick(&s->s, &KINDS[0], v, &s->load, s->air);
        else
            motor_step(&KINDS[0].motor, &s->s.m, &s->load, BRIDGE_OPEN, 0, s->air, TICK_SECONDS);
        fastest[i] = fmax(fastest[i], fabs(s->s.m.speed));
    }
    if (most_amps > 0 && amps > most_amps)
        down_until = now + 200000 * US;
}

/* Bytes of all answers that end until `t`. Two at the same moment damage each other: the wire is
 * low as soon as one pulls it down. */
static void until(uint64_t t) {
    for (;;) {
        uint64_t first = UINT64_MAX;
        for (int i = 0; i < count; i++)
            if (servos[i].a.length && servos[i].due + 10 * US < first)
                first = servos[i].due + 10 * US;
        uint64_t next = first < ticked + STS_TICK ? first : ticked + STS_TICK;
        if (next > t)
            break;
        now = next > now ? next : now;
        if (next == ticked + STS_TICK) {
            ticked = next;
            tick();
            continue;
        }
        uint8_t byte = 0xff;
        for (int i = 0; i < count; i++) {
            servo *s = &servos[i];
            if (!s->a.length || s->due > first - 5 * US)
                continue;
            byte &= s->a.bytes[0];
            memmove(s->a.bytes, s->a.bytes + 1, --s->a.length);
            s->due += 10 * US;
        }
        guard_from_bus(&g, byte, (uint32_t)(now / US));
    }
    now = t > now ? t : now;
}

static void hear(uint8_t byte) {
    for (int i = 0; i < count && (rail || stuck) && supply() > 4; i++) {
        sts_answer a;
        if (servos[i].cut || !sts_hear(&servos[i].s, &KINDS[0], byte, now, &a))
            continue;
        servos[i].a = a;
        servos[i].due = now + a.after;
    }
}

void board_to_bus(const uint8_t *bytes, size_t n) {
    for (size_t i = 0; i < n; i++) {
        until(now + 10 * US);
        raw[sent++ % sizeof raw] = bytes[i];
        hear(bytes[i]);
    }
}

void board_to_computer(const uint8_t *bytes, size_t n) {
    for (size_t i = 0; i < n && usb; i++)
        inbox[received++ % sizeof inbox] = bytes[i];
}

void board_servo_supply(bool on) {
    if (on && !rail) {
        supplied = now;
        for (int i = 0; i < count; i++) {
            motor m = servos[i].s.m;
            memset(&servos[i].s, 0, sizeof(sts));
            sts_start(&servos[i].s, &KINDS[0], servos[i].air);
            servos[i].s.m.angle = m.angle;
            servos[i].s.reg[STS_ID] = servos[i].id;
            servos[i].s.reg[STS_MAX_ACCELERATION] = 254; /* LeRobot has written it */
            if (servos[i].most_volts)
                servos[i].s.reg[STS_MAX_VOLTS] = servos[i].most_volts;
            if (servos[i].max_torque)
                sts_put(&servos[i].s, STS_TORQUE_LIMIT, servos[i].max_torque * 10u);
            servos[i].a.length = 0;
        }
    }
    if (!on && rail)
        cut_at = now;
    rail = on;
}

void board_second_switch(bool may_close) {
    armed = may_close;
}

static void turn(void) {
    static uint64_t measured;
    uint32_t us = (uint32_t)(now / US);
    if (!stop_ok) /* what the gate on the board does */
        board_servo_supply(false);
    if (now - measured >= 1000 * US || measured > now) {
        measured = now;
        guard_supply(&g, (uint32_t)(supply() * 1000), (int32_t)(rail || stuck ? amps * 1000 : 0), us);
    }
    if (two)
        guard_second(&g, dead || (armed && contact), us);
    guard_step(&g, stop_ok, usb, us);
    until(now + 5 * US);
}

static void run(double seconds) {
    for (uint64_t end = now + (uint64_t)(seconds * 1e12); now < end;)
        turn();
}

/* Longer steps, for when nobody says anything. */
static void idle(double seconds) {
    for (uint64_t end = now + (uint64_t)(seconds * 1e12); now < end;) {
        turn();
        until(now + 1000 * US);
    }
}

static void set_up(int servos_there) {
    memset(servos, 0, sizeof servos);
    count = servos_there;
    for (int i = 0; i < count; i++)
        servos[i] = (servo){.load = {.low = -1e6, .high = 1e6}, .id = (uint8_t)(i + 1), .air = 25};
    rail = false;
    stop_ok = usb = true;
    volts = 12;
    amps = 0;
    received = sent = 0;
    most_amps = 0;
    down_until = 0;
    stuck = two = dead = false;
    contact = true;
    /* Shortly before the 32 bits of the microseconds wrap around. */
    now = ticked = (4294967296ull - 1200000) * US;
    guard_start(&g, false, (uint32_t)(now / US));
}

/* Until it has looked who is there. */
static void start(int servos_there) {
    set_up(servos_there);
    run(0.3);
    CHECK(rail && g.state == GUARD_RUN);
    run(0.5);
    CHECK(g.state == GUARD_RUN && g.known == servos_there);
    memset(fastest, 0, sizeof fastest);
}

/* --------------------------------------------------------- the computer */

static void say(const uint8_t *bytes, size_t n) {
    for (size_t i = 0; i < n; i++) {
        CHECK(guard_has_room(&g));
        guard_from_computer(&g, bytes[i], (uint32_t)(now / US));
    }
}

/* Says it and waits for so many bytes, for at most 20 ms. Returns the first. */
static const uint8_t *question(const uint8_t *packet, size_t n, size_t wanted) {
    received = 0;
    say(packet, n);
    for (uint64_t end = now + 20000 * US; now < end && received < wanted;)
        turn();
    return inbox;
}

static int read_board(uint8_t at) {
    uint8_t packet[8];
    const uint8_t *a = question(packet, servo_read(packet, GUARD_ID, at, 1), 7);
    CHECK(received == 7);
    return a[5];
}

static void command(uint8_t what) {
    uint8_t packet[SERVO_PACKET];
    question(packet, servo_write(packet, GUARD_ID, GUARD_REG_COMMAND, &what, 1), 6);
    CHECK(received == 6);
}

static size_t goals(uint8_t *packet, double degrees) {
    uint8_t ids[MOST], data[2 * MOST];
    for (int i = 0; i < count; i++) {
        int goal = 2048 + (int)(degrees * 4096 / 360);
        ids[i] = servos[i].id;
        data[2 * i] = (uint8_t)goal;
        data[2 * i + 1] = (uint8_t)(goal >> 8);
    }
    return servo_sync_write(packet, ids, (uint8_t)count, SERVO_REG_GOAL, data, 2);
}

/* The program says the same again and again. */
static void insist(double degrees, double seconds) {
    for (uint64_t end = now + (uint64_t)(seconds * 1e12); now < end; run(0.02)) {
        uint8_t packet[SERVO_PACKET];
        say(packet, goals(packet, degrees));
    }
}

static size_t positions(uint8_t *packet) {
    uint8_t ids[MOST];
    for (int i = 0; i < count; i++)
        ids[i] = servos[i].id;
    return servo_sync_read(packet, ids, (uint8_t)count, SERVO_REG_POSITION, 2);
}

/* As LeRobot does it: read all, tell all, 50 times a second. The path is a sine of 30 degrees that
 * takes 4 seconds. Returns how many rounds went unanswered. */
static int teach(double seconds) {
    static double phase;
    int silent = 0;
    for (uint64_t end = now + (uint64_t)(seconds * 1e12); now < end; phase += 0.02) {
        uint8_t packet[SERVO_PACKET];
        uint64_t round = now + 20000 * US;
        question(packet, positions(packet), 8 * (size_t)count);
        silent += received != 8 * (size_t)count;
        say(packet, goals(packet, 30 * sin(phase * 1.5707963)));
        while (now < round)
            turn();
    }
    return silent;
}

/* -------------------------------------------------------------- the tests */

/* The same words to a servo behind the guard and to one of its own: the same bytes come back. */
static void a_program_notices_nothing(void) {
    static const uint8_t words[][24] = {
        {6, 0xff, 0xff, 1, 2, 1, 0xfb},                             /* ping */
        {6, 0xff, 0xff, 9, 2, 1, 0xf3},                             /* nobody */
        {6, 0xff, 0xff, 1, 2, 1, 0xfa},                             /* wrong sum */
        {8, 0xff, 0xff, 1, 4, 2, 0x38, 2, 0xbe},                    /* the example of the manual: position */
        {8, 0xff, 0xff, 1, 4, 2, 0, 80, 0xa8},                      /* long */
        {13, 0xff, 0xff, 1, 9, 3, 0x2a, 0, 8, 0, 0, 0xe8, 3, 0xd5}, /* the example of the manual: goal */
        {3, 1, 2, 3},                                               /* no packet at all */
        {9, 0xff, 0xff, 0xff, 1, 4, 2, 0x38, 2, 0xbe},              /* one ff too many */
        {8, 0xff, 0xff, 1, 4, 3, 0x37, 0, 0xc0},                    /* unlock */
    };
    start(1);
    sts alone = servos[0].s;
    for (size_t w = 0; w < sizeof words / sizeof *words; w++) {
        uint8_t want[SERVO_PACKET];
        size_t wanted = 0;
        for (int i = 0; i < words[w][0]; i++) {
            sts_answer a;
            if (sts_hear(&alone, &KINDS[0], words[w][1 + i], now + (uint64_t)i * 10 * US, &a))
                memcpy(want, a.bytes, wanted = a.length);
        }
        received = 0;
        say(words[w] + 1, words[w][0]);
        run(0.012); /* with the 5 ms after which a servo forgets half a packet */
        CHECK(received == wanted && !memcmp(inbox, want, wanted));
    }
    /* And the bytes of the computer arrive on the bus in their order, whatever they are. */
    start(0);
    uint8_t noise[4000];
    uint32_t seed = 1;
    sent = 0;
    for (size_t i = 0; i < sizeof noise; i++) {
        seed = seed * 1664525 + 1013904223;
        noise[i] = (uint8_t)(seed >> 24 > 200 ? 0xff : seed >> 24);
        if (noise[i] == GUARD_ID)
            noise[i] = 0;
        while (!guard_has_room(&g))
            turn();
        say(&noise[i], 1);
    }
    run(1);
    CHECK(sent == sizeof noise && !memcmp(raw, noise, sizeof noise));
}

static void many_at_once(void) {
    start(6);
    uint8_t packet[SERVO_PACKET];
    question(packet, servo_ping(packet, SERVO_EVERYBODY), 36);
    CHECK(received == 36);
    for (int i = 0; i < 6; i++)
        CHECK(inbox[6 * i + 2] == i + 1);
    CHECK(read_board(GUARD_REG_SERVOS) == 6 && read_board(GUARD_REG_NUMBER) == GUARD_ID);
    /* The guard's own questions take little from the computer: robots of this kind run at 30 to
     * 50 rounds a second. */
    int rounds = 0;
    for (uint64_t end = now + 1000000 * US; now < end; rounds++) {
        question(packet, positions(packet), 48);
        CHECK(received == 48);
    }
    printf("%d rounds of six positions in a second\n", rounds);
    CHECK(rounds > 200);
    CHECK(teach(4) == 0);
    CHECK(g.state == GUARD_RUN);
    CHECK(read_board(GUARD_REG_LAST_WHY) == WHY_NOTHING && read_board(GUARD_REG_LAST_SERVO) == 0);
}

/* The arm rests where it was when the guard stepped in, and the computer cannot move it. */
static void rests(guard_why why, int who) {
    CHECK(g.state == GUARD_HOLD && g.why == why && g.who == who);
    double angle[MOST];
    run(0.3);
    for (int i = 0; i < count; i++)
        angle[i] = DEGREES(servos[i].s);
    teach(1);
    for (int i = 0; i < count; i++)
        CHECK(fabs(DEGREES(servos[i].s) - angle[i]) < 0.5);
    CHECK(read_board(GUARD_REG_LAST_WHY) == (int)why && read_board(GUARD_REG_LAST_SERVO) == who);
    CHECK(read_board(GUARD_REG_WHY) == (int)why && read_board(GUARD_REG_SERVO) == who);
}

static void moving(int servos_there) {
    start(servos_there);
    CHECK(teach(2.3) == 0);
}

static void one_is_blocked(void) {
    moving(6);
    double at = servos[2].s.m.angle;
    servos[2].load.low = at - 0.01, servos[2].load.high = at + 0.01;
    /* What the program asks of it is far enough away for the whole torque. */
    uint8_t packet[SERVO_PACKET];
    say(packet, goals(packet, 60));
    uint64_t begun = now;
    while (g.state == GUARD_RUN && now < begun + 5000000 * US)
        turn();
    printf("blocked servo: held after %.2f s\n", (double)(now - begun) * 1e-12);
    /* A goal that swings to and fro comes back after a second, and would press again and again without being noticed.
     */
    CHECK(now - begun < 950000 * US);
    rests(WHY_BLOCKED, 3);
    CHECK(amps < 1);
    run(5);
    CHECK(g.state == GUARD_HOLD); /* it is enough */
    servos[2].load.low = -1e6, servos[2].load.high = 1e6;
    command(COMMAND_CLEAR);
    CHECK(g.state == GUARD_RUN && teach(2) == 0 && g.state == GUARD_RUN);
}

static void all_are_blocked(void) {
    moving(6);
    g.sockets = 2; /* or one contact would be too much for longer */
    for (int i = 0; i < 6; i++) {
        double at = servos[i].s.m.angle;
        servos[i].load.low = at - 0.01, servos[i].load.high = at + 0.01;
    }
    uint8_t packet[SERVO_PACKET];
    say(packet, goals(packet, 60));
    run(0.4);
    CHECK(g.state == GUARD_RUN && amps > 14);
    run(0.3);
    rests(WHY_CURRENT, 0);
    CHECK(amps < 2);
}

static void bus_is_cut(void) {
    moving(6);
    servos[4].cut = servos[5].cut = true;
    run(1);
    CHECK(g.state == GUARD_HOLD && g.why == WHY_LOST && (g.who == 5 || g.who == 6));
    CHECK(teach(0.5) > 0 && g.state == GUARD_HOLD);
    servos[4].cut = servos[5].cut = false;
    guard_button(&g, (uint32_t)(now / US));
    CHECK(teach(1) == 0 && g.state == GUARD_RUN);
}

static void two_have_one_number(void) {
    start(6);
    servos[3].s.reg[STS_ID] = 2;
    servos[3].s.m.angle = 1; /* or their answers would be the same */
    uint8_t packet[SERVO_PACKET];
    teach(1);
    /* The ping of both is the same; what they say about themselves is not. */
    question(packet, servo_ping(packet, 2), 6);
    run(1);
    CHECK(g.state == GUARD_HOLD && g.why == WHY_GARBLED && g.who == 2);
}

/* One that a program has told to answer at once and one from its box, half a millisecond later: every answer is whole,
 * and the second comes when nobody has asked. */
static void two_with_one_number_that_answer_in_turn(void) {
    set_up(3);
    servos[2].id = 2;
    run(1);
    CHECK(g.state == GUARD_RUN && g.known == 2); /* both say the same at the same time */
    servos[1].s.reg[STS_RETURN_DELAY] = 0;
    run(1);
    CHECK(g.state == GUARD_HOLD && g.why == WHY_GARBLED && g.who == 2);
    /* Whoever takes one away goes on. */
    servos[2].cut = true;
    guard_button(&g, (uint32_t)(now / US));
    run(2);
    CHECK(g.state == GUARD_RUN && g.known == 2);
}

static void one_gets_hot(void) {
    moving(6);
    servos[1].s.m.body = 70;
    run(0.5);
    rests(WHY_HOT, 2);
    CHECK(rail);
    /* A load of 1 Nm on the shoulder: it sinks, it does not drop. */
    servos[1].load.torque = -1;
    servos[1].load.low = -2;
    double fastest = 0;
    for (uint64_t end = now + 7000000 * US; now < end && g.state != GUARD_OFF;) {
        servos[1].s.m.body = 70;
        servos[1].air = 70;
        turn();
        if (-servos[1].s.m.speed > fastest)
            fastest = -servos[1].s.m.speed;
    }
    CHECK(g.state == GUARD_OFF && !rail && g.why == WHY_HOT);
    printf("sinks at up to %.2f rad/s\n", fastest);
    guard_button(&g, (uint32_t)(now / US));
    run(0.5);
    CHECK(rail && g.state == GUARD_RUN);
}

static void supply_sags(void) {
    moving(6);
    volts = 9;
    CHECK(teach(2) == 0 && g.state == GUARD_RUN);
    volts = 8;
    run(0.05);
    volts = 12;
    CHECK(teach(1) == 0 && g.state == GUARD_RUN);
    volts = 8;
    run(0.15);
    rests(WHY_LOW, 0);
    volts = 12;
    run(0.1);
    command(COMMAND_CLEAR);
    CHECK(g.state == GUARD_RUN);
    command(COMMAND_CLEAR);
    run(0.2);
    volts = 15;
    run(0.02);
    CHECK(g.state == GUARD_OFF && !rail && g.why == WHY_HIGH);
    run(1);
    CHECK(!rail);
}

/* The plug is out for a second while a program moves the arm and goes on talking. Nothing may move by itself when it is
 * back, but the arm does not hang without torque either. */
static void the_plug_is_out(void) {
    moving(6);
    servos[5].s.reg[STS_TORQUE] = 0; /* this one was led by hand */
    run(0.15);
    volts = 0;
    run(0.15);
    teach(1);
    CHECK(g.state == GUARD_OFF && !rail && g.why == WHY_LOW);
    /* The button lets nothing go that has no supply. */
    guard_button(&g, (uint32_t)(now / US));
    CHECK(g.why == WHY_LOW);
    volts = 12;
    teach(0.6);
    CHECK(rail);
    rests(WHY_LOW, 0);
    for (int i = 0; i < 6; i++)
        CHECK(servos[i].s.reg[STS_TORQUE] == (i < 5));
    teach(3);
    CHECK(g.state == GUARD_HOLD && rail);
    guard_button(&g, (uint32_t)(now / US));
    CHECK(teach(2) == 0 && g.state == GUARD_RUN);
    /* With the stop pressed meanwhile it is a stop like any other. */
    volts = 0;
    run(0.3);
    stop_ok = false;
    run(0.1);
    stop_ok = true;
    volts = 12;
    run(1);
    CHECK(!rail && g.why == WHY_STOP);
}

/* One joint jumps by 90 degrees as fast as it can when the board takes hold. */
static void holds_where_it_comes_to_rest(void) {
    static const uint8_t P[] = {16, 32};
    static const double AFTER[] = {0.08, 0.15, 0.25, 0.32, 0.38};
    double worst = 0;
    for (size_t p = 0; p < 2; p++)
        for (size_t t = 0; t < 5; t++)
            for (int with = 0; with < 2; with++) {
                start(6);
                for (int i = 0; i < 6; i++) {
                    servos[i].s.reg[STS_P] = P[p];
                    servos[i].s.reg[STS_ACCELERATION] = 254;
                    servos[i].load.torque = with ? -1 : 0;
                    servos[i].load.low = -2;
                }
                insist(0, 1);
                uint8_t packet[SERVO_PACKET];
                say(packet, goals(packet, 90));
                run(AFTER[t]);
                const double speed = servos[0].s.m.speed * 180 / 3.14159265358979;
                usb = false;
                run(0.002);
                CHECK(g.state == GUARD_HOLD && g.why == WHY_COMPUTER);
                const double from = DEGREES(servos[0].s);
                double most[6] = {-1e9, -1e9, -1e9, -1e9, -1e9, -1e9};
                for (uint64_t end = now + 1000000 * US; now < end;) {
                    turn();
                    for (int i = 0; i < 6; i++)
                        most[i] = fmax(most[i], DEGREES(servos[i].s));
                }
                for (int i = 0; i < 6; i++)
                    worst = fmax(worst, most[i] - DEGREES(servos[i].s));
                printf("P %d load %d: held at %.0f deg/s, runs on %.1f, back %.1f\n", P[p], with, speed, most[0] - from,
                       most[0] - DEGREES(servos[0].s));
            }
    CHECK(worst < 4); /* 1 Nm alone bend a servo with P 16, which gives 18 Nm/rad, by 3.2 degrees */
}

/* The jaws meet something and the goal lies 23 degrees behind it: a minute of that, while the others work. */
static void a_gripper_presses(void) {
    moving(6);
    CHECK(read_board(GUARD_REG_GRIPPER) == 6);
    const double at = servos[5].s.m.angle;
    double hottest = 0, late = 0;
    for (int again = 0; again < 2; again++) {
        servos[5].load.low = at - 0.01, servos[5].load.high = at + 0.01;
        for (int i = 0; i < 3000; i++) {
            uint8_t packet[SERVO_PACKET], id = 6, data[2];
            const int goal = 2048 + (int)(at / STS_RADIANS) - 262;
            data[0] = (uint8_t)goal, data[1] = (uint8_t)(goal >> 8);
            count = 5;
            say(packet, goals(packet, 30 * sin(i * 0.0314)));
            count = 6;
            say(packet, servo_sync_write(packet, &id, 1, SERVO_REG_GOAL, data, 2));
            run(0.02);
            hottest = fmax(hottest, servos[5].s.m.body);
            if (i == 2999)
                late = fabs(servos[5].s.m.amps);
            CHECK(g.state == GUARD_RUN);
        }
        printf("gripper after a minute: %.2f A, %.0f degrees C\n", late, hottest);
        CHECK(late > 0.4 && hottest < SERVO_HOT);
        /* It lets go, and is as strong as before. */
        servos[5].load.low = -1e6, servos[5].load.high = 1e6;
        teach(2);
        CHECK(g.state == GUARD_RUN && sts_word(&servos[5].s, STS_TORQUE_LIMIT) == 1000);
    }
    /* Another servo that does the same is blocked. */
    uint8_t packet[SERVO_PACKET], none = 0;
    question(packet, servo_write(packet, GUARD_ID, GUARD_REG_GRIPPER, &none, 1), 6);
    servos[5].load.low = at - 0.01, servos[5].load.high = at + 0.01;
    say(packet, goals(packet, 60));
    run(2);
    CHECK(g.state == GUARD_HOLD && g.why == WHY_BLOCKED && g.who == 6);
}

/* LeRobot sets each servo softer, P 16, and lets that of the gripper report too much current at 250 steps of 6.5 mA
 * after 2 s (`configure` in its so_follower.py). Its jaws close on something before their goal. Wherever that is, the
 * board lets them press less before the servo lets go of it. */
static void a_gripper_that_lerobot_has_set(void) {
    for (int behind = 12; behind <= 26; behind += behind < 18 ? 1 : 4) {
        start(6);
        for (int i = 0; i < 6; i++)
            servos[i].s.reg[STS_P] = 16;
        sts_put(&servos[5].s, STS_PROTECT_AMPS, 250);
        const double at = servos[5].s.m.angle;
        servos[5].load.low = at - 0.01, servos[5].load.high = at + 0.01;
        const int goal = 2048 + (int)(at / STS_RADIANS) - (int)(behind * 4096 / 360.0);
        uint8_t packet[SERVO_PACKET], id = 6, data[2] = {(uint8_t)goal, (uint8_t)(goal >> 8)};
        double most = 0;
        for (int i = 0; i < 500; i++) {
            say(packet, servo_sync_write(packet, &id, 1, SERVO_REG_GOAL, data, 2));
            run(0.02);
            most = fmax(most, fabs(servos[5].s.m.amps));
        }
        printf("goal %d degrees behind: %.2f A at most, %.2f A after 10 s, why %d\n", behind, most,
               fabs(servos[5].s.m.amps), (int)g.why);
        CHECK(g.state == GUARD_RUN && !(servos[5].s.reg[STS_STATUS] & STS_OVERCURRENT));
    }
}

static void stop_in_motion(void) {
    moving(6);
    stop_ok = false;
    turn();
    CHECK(!rail && g.state == GUARD_OFF && g.why == WHY_STOP);
    run(0.1);
    CHECK(read_board(GUARD_REG_LAST_WHY) == WHY_STOP && read_board(GUARD_REG_LAST_SERVO) == 0);
    /* Whoever lets the button go does not start the arm by that. */
    stop_ok = true;
    run(2);
    CHECK(!rail);
    guard_button(&g, (uint32_t)(now / US));
    run(0.5);
    CHECK(rail && g.state == GUARD_RUN);
    CHECK(servos[0].s.reg[STS_TORQUE] == 0);
    stop_ok = false;
    run(0.1);
    guard_button(&g, (uint32_t)(now / US)); /* while it is still pressed */
    run(0.5);
    CHECK(!rail && g.state == GUARD_OFF);
}

static void computer_goes_away(void) {
    moving(6);
    uint8_t packet[SERVO_PACKET];
    say(packet, goals(packet, 90));
    run(0.1);
    usb = false;
    run(0.02);
    double before = DEGREES(servos[0].s);
    run(1);
    CHECK(g.state == GUARD_HOLD && g.why == WHY_COMPUTER);
    printf("USB pulled: %.1f degrees more\n", DEGREES(servos[0].s) - before);
    CHECK(DEGREES(servos[0].s) < 80);
    usb = true;
    run(0.5);
    CHECK(g.state == GUARD_HOLD); /* nobody has looked at the arm yet */
    command(COMMAND_CLEAR);
    CHECK(g.state == GUARD_RUN && teach(1) == 0);
}

static void short_circuit(void) {
    moving(1);
    guard_short(&g, (uint32_t)(now / US));
    CHECK(!rail && g.state == GUARD_OFF && g.why == WHY_SHORT);
    run(1);
    CHECK(!rail); /* until somebody says so */
    command(COMMAND_CLEAR);
    run(0.5);
    CHECK(rail && g.state == GUARD_RUN);
}

static void a_program_stops_it(void) {
    moving(6);
    command(COMMAND_STOP);
    rests(WHY_ASKED, 0);
    command(COMMAND_SINK);
    CHECK(g.state == GUARD_SINK);
    command(COMMAND_CLEAR); /* not before it is down */
    CHECK(g.state == GUARD_SINK);
    run(3.2);
    CHECK(g.state == GUARD_OFF && !rail);
}

/* LeRobot takes its leave by telling one servo after the other to let go. The arm must not stay stiff for good then,
 * nor fall. */
static void a_program_lets_go_of_what_is_held(void) {
    const uint8_t none = 0, one = 1;
    uint8_t packet[SERVO_PACKET];
    moving(6);
    command(COMMAND_STOP);
    run(0.1);
    for (uint8_t id = 1; id < 6; id++)
        question(packet, servo_write(packet, id, SERVO_REG_TORQUE, &none, 1), 6);
    /* It has thought better of one. */
    question(packet, servo_write(packet, 2, SERVO_REG_TORQUE, &one, 1), 6);
    question(packet, servo_write(packet, 6, SERVO_REG_TORQUE, &none, 1), 6);
    run(0.1);
    CHECK(g.state == GUARD_HOLD);
    question(packet, servo_write(packet, 2, SERVO_REG_TORQUE, &none, 1), 6);
    run(0.1);
    CHECK(g.state == GUARD_SINK && servos[0].s.reg[STS_TORQUE] == 1);
    run(3.2);
    CHECK(g.state == GUARD_OFF && !rail);

    /* What it said before a stop does not count for the next. */
    moving(6);
    command(COMMAND_STOP);
    run(0.1);
    for (uint8_t id = 1; id < 6; id++)
        question(packet, servo_write(packet, id, SERVO_REG_TORQUE, &none, 1), 6);
    command(COMMAND_CLEAR);
    run(0.1);
    command(COMMAND_STOP);
    run(0.1);
    question(packet, servo_write(packet, 6, SERVO_REG_TORQUE, &none, 1), 6);
    run(0.1);
    CHECK(g.state == GUARD_HOLD);
    say(packet, servo_write(packet, SERVO_EVERYBODY, SERVO_REG_TORQUE, &none, 1));
    run(0.1);
    CHECK(g.state == GUARD_SINK);
}

/* A servo that gets another number is not missed. */
static void numbers_change(void) {
    moving(2);
    uint8_t packet[SERVO_PACKET], id = 7;
    question(packet, servo_write(packet, 1, SERVO_REG_ID, &id, 1), 6);
    CHECK(received == 6);
    servos[0].id = 7;
    CHECK(teach(3) == 0 && g.state == GUARD_RUN);
}

static double fastest_of_all(void) {
    double most = 0;
    for (int i = 0; i < count; i++)
        most = fmax(most, fastest[i]);
    memset(fastest, 0, sizeof fastest);
    return most;
}

/* The program is elsewhere by the time that somebody says "go on". */
static void it_catches_up(void) {
    moving(6);
    const double before = fastest_of_all();
    command(COMMAND_STOP);
    run(0.3);
    const double at = DEGREES(servos[0].s);
    insist(at + 60, 0.5);
    CHECK(fabs(DEGREES(servos[0].s) - at) < 1);
    fastest_of_all();
    command(COMMAND_CLEAR);
    insist(at + 60, 1);
    CHECK(read_board(GUARD_REG_BEHIND) == 6 && DEGREES(servos[0].s) > at + 20);
    insist(at + 60, 1.5);
    CHECK(read_board(GUARD_REG_BEHIND) == 0);
    const double after = fastest_of_all();
    printf("fastest before a stop %.2f rad/s, after it %.2f rad/s\n", before, after);
    CHECK(after < before && fabs(DEGREES(servos[0].s) - at - 60) < 3);
    /* From now on it is as it was. */
    insist(at, 1);
    CHECK(fastest_of_all() > 2);

    /* After the supply was gone, too, though no servo knows of a stop then; and one word is enough. */
    stop_ok = false;
    run(0.1);
    stop_ok = true;
    guard_button(&g, (uint32_t)(now / US));
    run(1);
    CHECK(g.state == GUARD_RUN);
    fastest_of_all();
    uint8_t packet[SERVO_PACKET];
    say(packet, goals(packet, at + 40));
    run(2);
    CHECK(fastest_of_all() < before && fabs(DEGREES(servos[5].s) - at - 40) < 3);
    /* A program that switches the torque off means it. */
    command(COMMAND_STOP);
    run(0.1);
    command(COMMAND_CLEAR);
    say(packet, goals(packet, at));
    run(0.1);
    const uint8_t none = 0;
    question(packet, servo_write(packet, 1, SERVO_REG_TORQUE, &none, 1), 6);
    run(0.3);
    CHECK(servos[0].s.reg[STS_TORQUE] == 0 && servos[1].s.reg[STS_TORQUE] == 1);
    /* So does one that says it to all at once, while the others are still on their way. */
    CHECK(read_board(GUARD_REG_BEHIND) > 0);
    say(packet, servo_write(packet, SERVO_EVERYBODY, SERVO_REG_TORQUE, &none, 1));
    run(0.3);
    for (int i = 0; i < count; i++)
        CHECK(servos[i].s.reg[STS_TORQUE] == 0);
}

/* While it holds somebody has to look at it, too. */
static void rest_is_watched(void) {
    moving(6);
    command(COMMAND_STOP);
    run(1);
    servos[1].s.m.body = 70;
    servos[1].air = 70;
    run(4);
    CHECK(g.state == GUARD_SINK && g.why == WHY_ASKED);

    moving(6);
    command(COMMAND_STOP);
    idle(590);
    CHECK(g.state == GUARD_HOLD);
    idle(15);
    CHECK(g.state == GUARD_OFF && !rail);
}

static void supply_breaks_down(void) {
    moving(6);
    for (int i = 0; i < 6; i++) {
        double at = servos[i].s.m.angle;
        servos[i].load.low = at - 0.01, servos[i].load.high = at + 0.01;
    }
    most_amps = 6;
    uint8_t packet[SERVO_PACKET];
    say(packet, goals(packet, 60));
    run(2);
    CHECK(!rail && g.state == GUARD_OFF && g.why == WHY_GAVE_UP);

    /* It goes down in the moment in which the switch closes. */
    set_up(0);
    run(0.25);
    CHECK(rail);
    down_until = now + 200000 * US;
    run(2);
    CHECK(!rail && g.why == WHY_GAVE_UP);
}

static void the_switch_does_not_open(void) {
    moving(6);
    stuck = true;
    stop_ok = false;
    run(0.5);
    CHECK(g.why == WHY_STUCK);
    stop_ok = true;
    guard_button(&g, (uint32_t)(now / US));
    run(0.5);
    CHECK(g.why == WHY_STUCK && g.state == GUARD_OFF && !rail);

    set_up(6);
    stuck = true;
    run(1);
    CHECK(g.why == WHY_STUCK && !rail);
}

static void press(bool first, bool second) {
    stop_ok = first;
    contact = second;
}

static void button(void) {
    guard_button(&g, (uint32_t)(now / US));
    run(0.6);
}

/* Two contacts and two switches: whichever of them does not open, somebody notices when the stop is pressed, or before
 * the start, and the arm stays without a supply. */
static void two_ways_to_stop(void) {
    set_up(0);
    two = true;
    run(1);
    CHECK(rail && armed && g.state == GUARD_RUN);

    /* Slowly, the second contact first: a stop like any other. */
    press(true, false);
    run(0.1);
    CHECK(!rail && g.why == WHY_STOP);
    press(false, false);
    run(1);
    press(true, true);
    run(0.1);
    CHECK(!rail && g.why == WHY_STOP);
    button();
    CHECK(rail && g.why == WHY_NOTHING);

    /* The first contact is welded, then the second. The button of the board is no help, a press with which both open
     * is. */
    for (int welded = 0; welded < 2; welded++) {
        press(welded == 0, welded == 1);
        run(1);
        CHECK(!rail && g.why == WHY_SECOND);
        press(true, true);
        run(1);
        button();
        CHECK(!rail && g.why == WHY_SECOND);
        press(false, false);
        run(1);
        CHECK(!rail && g.why == WHY_STOP);
        press(true, true);
        button();
        CHECK(rail && g.state == GUARD_RUN);
    }

    /* Without a supply there is nothing behind the second switch, and that is no fault. */
    volts = 0;
    contact = false;
    run(2);
    CHECK(g.why != WHY_SECOND);
    volts = 12;
    contact = true;
    run(1);
    CHECK(rail);

    /* The second switch is dead when the board starts: the first one does not close. */
    set_up(0);
    two = dead = true;
    run(2);
    CHECK(!rail && !armed && g.why == WHY_SECOND);
    button();
    CHECK(!rail);

    /* The first one is: the second one opens instead. */
    set_up(6);
    two = stuck = true;
    run(1);
    CHECK(!rail && !armed && g.why == WHY_STUCK);
}

/* The arm of the parts list has servos for 7.4 V. */
static void servos_for_less(void) {
    set_up(6);
    for (int i = 0; i < 6; i++)
        servos[i].most_volts = 80;
    run(0.8);
    CHECK(!rail && g.why == WHY_RATING && g.who >= 1 && g.who <= 6);
    printf("servos for 8 V had 12 V for %.2f s\n", (double)(cut_at - supplied) * 1e-12);
    run(5);
    CHECK(!rail);

    set_up(6);
    volts = 5.2;
    run(1);
    CHECK(!rail && g.why == WHY_WEAK && g.last_why == WHY_NOTHING);
    volts = 12;
    run(0.5);
    CHECK(rail && g.state == GUARD_RUN);
}

/* Goals mean something else to them. */
static void wheels_stop(void) {
    for (int mode = 1; mode < 4; mode++) {
        start(2);
        uint8_t packet[SERVO_PACKET], as = (uint8_t)mode, on = 1, speed[2] = {0xe8, 3};
        question(packet, servo_write(packet, 1, SERVO_REG_MODE, &as, 1), 6);
        question(packet, servo_write(packet, 1, SERVO_REG_TORQUE, &on, 1), 6);
        question(packet, servo_write(packet, 1, mode == 2 ? STS_GOAL_PWM : SERVO_REG_GOAL_SPEED, speed, 2), 6);
        run(1);
        CHECK(mode == 3 || fabs(servos[0].s.m.speed) > 1);
        command(COMMAND_STOP);
        run(0.5);
        const double at = DEGREES(servos[0].s);
        run(0.5);
        CHECK(fabs(DEGREES(servos[0].s) - at) < 1);
    }
}

static void one_contact_carries_all(void) {
    for (int sockets = 1; sockets < 3; sockets++) {
        start(6);
        const uint8_t n = (uint8_t)sockets;
        uint8_t packet[SERVO_PACKET];
        question(packet, servo_write(packet, GUARD_ID, GUARD_REG_SOCKETS, &n, 1), 6);
        CHECK(read_board(GUARD_REG_SOCKETS) == sockets);
        say(packet, goals(packet, 0));
        run(0.2);
        for (int i = 0; i < 6; i++) {
            double at = servos[i].s.m.angle;
            servos[i].load.low = at - 0.001, servos[i].load.high = at + 0.001;
        }
        say(packet, goals(packet, 5)); /* so near that none of them pushes hard */
        uint64_t begun = now;
        while (g.state == GUARD_RUN && now < begun + 30000000 * US)
            idle(0.01);
        printf("%.1f A through %d: %.1f s\n", amps, sockets, (double)(now - begun) * 1e-12);
        CHECK(sockets == 2 ? g.state == GUARD_RUN : g.state == GUARD_HOLD && g.why == WHY_CONTACT);
    }
}

static void it_sinks_from_the_strength_it_had(void) {
    set_up(6);
    servos[5].max_torque = 50;
    run(0.8);
    CHECK(teach(1) == 0);
    command(COMMAND_SINK);
    uint32_t last = 500;
    for (uint64_t end = now + 2900000 * US; now < end;) {
        turn();
        uint32_t limit = sts_word(&servos[5].s, STS_TORQUE_LIMIT);
        CHECK(limit <= last);
        last = limit;
    }
    CHECK(last < 50);
}

/* It would be lost for the board, which knows one rate only. */
static void the_rate_stays(void) {
    start(2);
    uint8_t packet[SERVO_PACKET], rate = 4;
    sent = 0;
    question(packet, servo_write(packet, 1, SERVO_REG_BAUD, &rate, 1), 6);
    CHECK(received == 0 && servos[0].s.reg[STS_BAUD] == 0);
    rate = 0;
    question(packet, servo_write(packet, 1, SERVO_REG_BAUD, &rate, 1), 6);
    CHECK(received == 6);
}

/* Nobody answers to SYNC WRITE, and number 12 is not looked for at the start. */
static void a_program_only_writes(void) {
    set_up(2);
    servos[1].id = 12;
    run(0.8);
    insist(20, 1);
    CHECK(g.state == GUARD_RUN && read_board(GUARD_REG_SERVOS) == 2);
    double at = servos[1].s.m.angle;
    servos[1].load.low = at - 0.01, servos[1].load.high = at + 0.01;
    insist(80, 2);
    CHECK(g.state == GUARD_HOLD && g.why == WHY_BLOCKED && g.who == 12);
    /* Whoever was never there is not missed. */
    start(1);
    count = 2;
    servos[1] = (servo){.load = {.low = -1e6, .high = 1e6}, .id = 13, .cut = true};
    insist(20, 1);
    CHECK(g.state == GUARD_RUN && read_board(GUARD_REG_SERVOS) == 1);
}

static void the_board_restarts(void) {
    moving(6);
    guard_start(&g, true, (uint32_t)(now / US));
    CHECK(!rail);
    insist(80, 1);
    CHECK(!rail && g.why == WHY_RESTART);
    guard_button(&g, (uint32_t)(now / US));
    run(1);
    fastest_of_all();
    insist(80, 1);
    CHECK(rail && g.state == GUARD_RUN && fastest_of_all() < 1);
}

int main(void) {
    it_catches_up();
    rest_is_watched();
    supply_breaks_down();
    the_switch_does_not_open();
    two_ways_to_stop();
    servos_for_less();
    wheels_stop();
    one_contact_carries_all();
    it_sinks_from_the_strength_it_had();
    the_rate_stays();
    a_program_only_writes();
    the_board_restarts();
    a_program_notices_nothing();
    many_at_once();
    one_is_blocked();
    all_are_blocked();
    bus_is_cut();
    two_have_one_number();
    two_with_one_number_that_answer_in_turn();
    one_gets_hot();
    supply_sags();
    the_plug_is_out();
    holds_where_it_comes_to_rest();
    a_gripper_presses();
    a_gripper_that_lerobot_has_set();
    stop_in_motion();
    computer_goes_away();
    short_circuit();
    a_program_stops_it();
    a_program_lets_go_of_what_is_held();
    numbers_change();
    return 0;
}
