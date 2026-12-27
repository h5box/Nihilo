/* Six servos of registry/servo/sts3215 behind a pseudo terminal, without a board: what programs of
 * others can talk to as if a USB adapter with six servos were plugged in.
 *
 *     bus_server [seconds]        12 V, numbers 1 to 6, nothing on their shafts
 *
 * Prints the name of the terminal, then obeys lines on its standard input:
 *
 *     turn <id> <degrees>         somebody turns the shaft by hand, to there
 *     push <id> <Nm> <kg m2>      hangs a load on the shaft
 *     stop <id> <low> <high>      stops in degrees
 *     state <id>                  prints "<angle in degrees> <rad/s> <A> <C of the case>"
 *     cut                         takes the supply away, and `mend` brings it back
 *     button                      of the board, if there is one
 *
 * With GUARDED the firmware of examples/arm-driver stands between terminal and servos.
 *
 * It ends with its standard input. The time of the servos is that of the wall; if the machine is late they catch
 * up. Question and answer take the time that they need on a wire at the speed of the servos. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>

#include "sts.h"

#include "kinds.h" /* both servos of the package */
#ifdef GUARDED
#include "guard.h"
#endif

enum { SERVOS = 6 };

typedef struct line {
    sts s;
    shaft_load load;
    sts_answer answer;
    uint64_t due;
} line;

static line servos[SERVOS];
static bool powered = true;
static int port;
static uint64_t ticked; /* ps */

static void die(const char *what) {
    perror(what);
    exit(1);
}

static uint64_t wall(void) {
    static struct timespec first;
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    if (!first.tv_sec)
        first = t;
    return (uint64_t)((t.tv_sec - first.tv_sec) * 1000000000LL + t.tv_nsec - first.tv_nsec) * 1000;
}

#ifdef GUARDED
/* The firmware goes through the time in steps, also when the machine was busy with something else: it
 * would take an answer that lies ready for one that did not come. */
static uint64_t clock_now;

static uint64_t now(void) {
    return clock_now;
}
static bool late(uint64_t due) {
    const uint64_t to = wall(), step = clock_now + 50000000;
    clock_now = step < to ? step : to;
    if (due >= clock_now)
        return step < to;
    clock_now = due;
    return true;
}
#else
static uint64_t now(void) {
    return wall();
}
static bool late(uint64_t due) {
    (void)due;
    return false;
}
#endif

static void switch_on(void) {
    for (int i = 0; i < SERVOS; i++) {
        double angle = servos[i].s.m.angle;
        memset(&servos[i].s, 0, sizeof(sts));
        servos[i].s.m.angle = angle;
        sts_start(&servos[i].s, &KINDS[0], 25);
        servos[i].s.reg[STS_ID] = (uint8_t)(i + 1);
        servos[i].answer.length = 0;
    }
}

static void tick_until(uint64_t t) {
    for (; ticked + STS_TICK <= t; ticked += STS_TICK)
        for (int i = 0; i < SERVOS && powered; i++)
            sts_tick(&servos[i].s, &KINDS[0], 12, &servos[i].load, 25);
}

/* Every servo hears every byte of the host. That the servos hear each other as well changes
 * nothing for them, since an answer carries the number of its sender. */
static void hear(const uint8_t *bytes, size_t n, uint64_t t) {
    for (size_t b = 0; b < n && powered; b++)
        for (int i = 0; i < SERVOS; i++) {
            line *l = &servos[i];
            sts_answer a;
            t += i ? 0 : 10000000000000ull / sts_baud(&l->s);
            if (sts_hear(&l->s, &KINDS[0], bytes[b], t, &a)) {
                l->answer = a;
                l->due = t + a.after + a.length * 10000000000000ull / sts_baud(&l->s);
            }
        }
}

static uint64_t next_answer(int *who) {
    uint64_t due = UINT64_MAX;
    for (int i = 0; i < SERVOS; i++)
        if (servos[i].answer.length && servos[i].due < due) {
            due = servos[i].due;
            *who = i;
        }
    return due;
}

static void to_computer(const uint8_t *bytes, size_t n) {
    if (write(port, bytes, n) != (ssize_t)n)
        die("write");
}

#ifdef GUARDED
static guard g;
static double volts = 12;

static uint32_t micros(void) {
    return (uint32_t)(now() / 1000000);
}
void board_to_bus(const uint8_t *bytes, size_t n) {
    uint64_t t = now();
    tick_until(t);
    hear(bytes, n, t);
}
void board_to_computer(const uint8_t *bytes, size_t n) {
    to_computer(bytes, n);
}
void board_second_switch(bool may_close) {
    (void)may_close; /* this one has none */
}

void board_servo_supply(bool on) {
    if (on)
        switch_on();
    powered = on;
}
/* No question of the computer comes faster than this. */
#define PAUSE 50000000ull
#else
#define PAUSE STS_TICK
#endif

static void obey(char *text) {
    int id;
    double a = 0, b = 0;
    char word[16];
    int n = sscanf(text, "%15s %d %lf %lf", word, &id, &a, &b);
    line *l = &servos[n > 1 && id >= 1 && id <= SERVOS ? id - 1 : 0];
    if (!strcmp(word, "turn"))
        l->s.m.angle = a * STS_RADIANS * STS_STEPS / 360;
    else if (!strcmp(word, "push"))
        l->load.torque = a, l->load.inertia = b;
    else if (!strcmp(word, "stop"))
        l->load.low = a * STS_RADIANS * STS_STEPS / 360, l->load.high = b * STS_RADIANS * STS_STEPS / 360;
    else if (!strcmp(word, "cut")) {
        powered = false;
#ifdef GUARDED
        volts = 0;
#endif
    } else if (!strcmp(word, "mend"))
#ifdef GUARDED
        volts = 12;
#else
        switch_on(), powered = true;
#endif
    else if (!strcmp(word, "button")) {
#ifdef GUARDED
        guard_button(&g, micros());
#endif
    } else if (strcmp(word, "state"))
        fprintf(stderr, "bus_server: what is `%s`?\n", word);
    printf("%.6f %.6f %.6f %.3f\n", l->s.m.angle / STS_RADIANS * 360 / STS_STEPS, l->s.m.speed, l->s.m.amps,
           l->s.m.body);
}

int main(int count, char **args) {
    double seconds = count > 1 ? atof(args[1]) : 3600;
    port = posix_openpt(O_RDWR | O_NOCTTY);
    if (port < 0 || grantpt(port) || unlockpt(port))
        die("pseudo terminal");
    /* Held open here, so that a client may come and go. */
    int kept = open(ptsname(port), O_RDWR | O_NOCTTY);
    struct termios raw;
    if (kept < 0 || tcgetattr(kept, &raw))
        die("pseudo terminal");
    cfmakeraw(&raw);
    tcsetattr(kept, TCSANOW, &raw);
    fcntl(port, F_SETFL, O_NONBLOCK);
    setvbuf(stdout, NULL, _IOLBF, 0);
    for (int i = 0; i < SERVOS; i++)
        servos[i].load = (shaft_load){.low = -1e6, .high = 1e6};
    switch_on();
#ifdef GUARDED
    powered = false;
    guard_start(&g, false, micros());
#endif
    printf("%s\n", ptsname(port));
    while (now() < (uint64_t)(seconds * 1e12)) {
        int who = 0;
        const bool hurry = late(next_answer(&who));
        uint64_t t = now();
        tick_until(t);
#ifdef GUARDED
        double amps = 0;
        for (int i = 0; i < SERVOS && powered; i++)
            amps += servos[i].s.m.amps * servos[i].s.duty;
        guard_supply(&g, (uint32_t)(volts * 1000), (int32_t)(amps * 1000), micros());
        guard_step(&g, true, true, micros());
#endif
        uint64_t due = next_answer(&who);
        if (due <= t) {
            sts_answer *a = &servos[who].answer;
#ifdef GUARDED
            sts_answer copy = *a;
            a->length = 0;
            for (int i = 0; i < copy.length; i++)
                guard_from_bus(&g, copy.bytes[i], micros());
#else
            to_computer(a->bytes, a->length);
            a->length = 0;
#endif
            continue;
        }
        uint64_t rest = hurry ? 0 : due - t < PAUSE ? due - t : PAUSE;
        struct timespec wait = {0, (long)(rest / 1000)};
        struct pollfd in[] = {{port, POLLIN, 0}, {0, POLLIN, 0}};
        if (ppoll(in, 2, &wait, NULL) < 0 && errno != EINTR)
            die("poll");
        uint8_t bytes[4096];
        size_t room = sizeof bytes;
#ifdef GUARDED
        room = GUARD_QUEUE - g.queued;
#endif
        ssize_t n = in[0].revents & POLLIN && room ? read(port, bytes, room) : 0;
        if (n > 0) {
            t = now();
            tick_until(t);
#ifdef GUARDED
            for (ssize_t i = 0; i < n; i++)
                guard_from_computer(&g, bytes[i], micros());
#else
            hear(bytes, (size_t)n, t);
#endif
        }
        if (in[1].revents & (POLLIN | POLLHUP)) {
            char text[128];
            if (!fgets(text, sizeof text, stdin))
                return 0;
            obey(text);
        }
    }
    return 0;
}
