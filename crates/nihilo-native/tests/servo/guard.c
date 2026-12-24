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
    sts_answer a;
    uint64_t due; /* of its first byte */
} servo;

static servo servos[MOST];
static int count;
static uint64_t now, ticked;
static bool rail, stop_ok, usb;
static double volts, amps;
static guard g;
static uint8_t inbox[1 << 16];
static size_t received;
static int remembered, times_remembered;
static uint64_t supplied, cut_at;
static uint8_t raw[1 << 16]; /* what went over the bus from the guard */
static size_t sent;

static void fail(const char *what, int line) {
    fprintf(stderr, "tests/servo/guard.c:%d: %s (state %d, why %d, servo %d, %.3f s, %.2f A)\n", line, what, g.state,
            g.why, g.who, (double)now * 1e-12, amps);
    exit(1);
}

/* ------------------------------------------------------------ the world */

static void tick(void) {
    amps = 0;
    for (int i = 0; i < count && rail && volts > 4; i++)
        amps += sts_tick(&servos[i].s, &KINDS[0], volts, &servos[i].load, servos[i].air);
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
    for (int i = 0; i < count && rail && volts > 4; i++) {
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
            servos[i].a.length = 0;
        }
    }
    if (!on && rail)
        cut_at = now;
    rail = on;
}

void board_remember(guard_why why, uint8_t servo) {
    remembered = why << 8 | servo;
    times_remembered++;
}

static void turn(void) {
    static uint64_t measured;
    uint32_t us = (uint32_t)(now / US);
    if (!stop_ok) /* what the gate on the board does */
        board_servo_supply(false);
    if (now - measured >= 1000 * US || measured > now) {
        measured = now;
        guard_supply(&g, (uint32_t)(volts * 1000), (int32_t)(rail ? amps * 1000 : 0), us);
    }
    guard_step(&g, stop_ok, usb, us);
    until(now + 5 * US);
}

static void run(double seconds) {
    for (uint64_t end = now + (uint64_t)(seconds * 1e12); now < end;)
        turn();
}

static void start(int servos_there) {
    memset(servos, 0, sizeof servos);
    count = servos_there;
    for (int i = 0; i < count; i++)
        servos[i] = (servo){.load = {.low = -1e6, .high = 1e6}, .id = (uint8_t)(i + 1), .air = 25};
    rail = false;
    stop_ok = usb = true;
    volts = 12;
    amps = 0;
    received = sent = 0;
    remembered = -1;
    times_remembered = 0;
    /* Shortly before the 32 bits of the microseconds wrap around. */
    now = ticked = (4294967296ull - 700000) * US;
    guard_start(&g, WHY_HOT, 3, (uint32_t)(now / US));
    run(0.3);
    CHECK(rail && g.state == GUARD_RUN);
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
    CHECK(g.state == GUARD_RUN && times_remembered == 0);
    CHECK(read_board(GUARD_REG_LAST_WHY) == WHY_HOT && read_board(GUARD_REG_LAST_SERVO) == 3);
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
    CHECK(remembered == ((int)why << 8 | who) && times_remembered == 1);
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
    for (int i = 0; i < 6; i++) {
        double at = servos[i].s.m.angle;
        servos[i].load.low = at - 0.01, servos[i].load.high = at + 0.01;
    }
    uint8_t packet[SERVO_PACKET];
    say(packet, goals(packet, 60));
    run(0.4);
    CHECK(g.state == GUARD_RUN && amps > 14);
    run(0.2);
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
    /* The plug is out and comes back: like a new start. */
    volts = 0;
    run(0.5);
    CHECK(g.state == GUARD_OFF && !rail);
    volts = 12;
    run(0.5);
    CHECK(g.state == GUARD_RUN && rail);
    volts = 15;
    run(0.02);
    CHECK(g.state == GUARD_OFF && !rail && g.why == WHY_HIGH);
    run(1);
    CHECK(!rail);
}

static void stop_in_motion(void) {
    moving(6);
    stop_ok = false;
    turn();
    CHECK(!rail && g.state == GUARD_OFF && g.why == WHY_STOP);
    run(0.1);
    CHECK(remembered == WHY_STOP << 8);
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
    run(0.01);
    CHECK(g.state == GUARD_RUN && teach(1) == 0);
}

static void short_circuit(void) {
    moving(1);
    for (int i = 0; i < 100 && rail; i++) {
        guard_supply(&g, 11000, 30000, (uint32_t)(now / US));
        until(now + 100 * US);
    }
    CHECK(!rail && g.why == WHY_SHORT);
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

/* A servo that gets another number is not missed. */
static void numbers_change(void) {
    moving(2);
    uint8_t packet[SERVO_PACKET], id = 7;
    question(packet, servo_write(packet, 1, SERVO_REG_ID, &id, 1), 6);
    CHECK(received == 6);
    servos[0].id = 7;
    CHECK(teach(3) == 0 && g.state == GUARD_RUN);
}

int main(void) {
    a_program_notices_nothing();
    many_at_once();
    one_is_blocked();
    all_are_blocked();
    bus_is_cut();
    two_have_one_number();
    one_gets_hot();
    supply_sags();
    stop_in_motion();
    computer_goes_away();
    short_circuit();
    a_program_stops_it();
    numbers_change();
    return 0;
}
