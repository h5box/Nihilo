/* hal_pulses(): every bit has the length that was asked for, on every output the package
 * offers and whatever interrupts do; one that takes too long is noticed; other outputs of the
 * timer go on afterwards. */
#include "calls.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

enum { OK = 0, ERANGE = -5, ELATE = -6 }; /* hal.h */
enum { INTERRUPT = 33 };                  /* takes `busy` us */

typedef struct times {
    uint32_t zero, one, period; /* ns */
} times;

/* What WS2812B lamps take, and the shortest period there is */
static const times lamps = {350, 650, 1300}, shortest = {250, 500, 800};

static const output strip = {PIN_PC4, 1, 4, 0, 0};
/* Two more of the same timer, and one of the other */
static const output buzz = {PIN_PD2, 1, 1, 0, 0}, other = {PIN_PC3, 1, 3, 0, 0}, slow = {PIN_PD4, 2, 1, 0, 0};

static double clock_error;
static nh_time ordered; /* the last call */

static void board(int remap) {
    rig_new(firmware[remap]);
    bench_stimulus(b, STIM_CLOCK_ERROR, clock_error);
    bench_power(b, true);
    reaches("main");
    run_for(5 * NH_MS);
    enable(INTERRUPT);
}

static void order_pulses(output o, int n, times t) {
    ordered = bench_now(b);
    set(symbol("argument") + 4 * 4, t.one);
    set(symbol("argument") + 4 * 5, t.period);
    order(CALL_PULSES, pin_code(o.pin), output_code(o), (uint32_t)n, t.zero);
}
static int result(void) {
    CHECK(run_until(is_done, 10 * NH_S));
    return (int32_t)word_of("result", 0);
}
static int pulses(output o, int n, times t) {
    order_pulses(o, n, t);
    return result();
}

static uint32_t longest(times t) {
    return t.zero > t.one ? t.zero : t.one;
}
/* Whether a step of the timer is a cycle of the core. */
static bool is_fine(times t) {
    return longest(t) <= 5300 && t.period <= 1365000;
}
/* A time as it comes out in the best case, and how far from that it may be; both in ps. The
 * bench knows the length of a cycle to a femtosecond. */
static double best(times t, uint32_t ns) {
    return (is_fine(t) ? round(ns * 0.048) / 0.048 : ns) * 1e3 / (1 + clock_error);
}
static double tolerance(times t) {
    double pulse = longest(t) / 255.0, period = t.period / 65536.0;
    return is_fine(t) ? 2 + 2e-8 * 1e3 * t.period : 1e3 * (pulse > period ? pulse : period);
}

/* Since the last call every pulse on the pin of `o` was a whole one, they came at whole
 * periods, and the last one is over. Returns whether they say `bytes`. */
static bool reads(output o, const uint8_t *bytes, int n, times t) {
    const bench_edge *e;
    int all = bench_edges(b, &e), bit = 0;
    double period = 0;
    nh_time rise = 0;
    bool same = true;
    for (int i = 0; i < all; i++) {
        if (e[i].pin != o.pin || e[i].at < ordered)
            continue;
        if (e[i].high) {
            double passed = (double)(e[i].at - rise);
            if (bit == 1)
                period = passed;
            double periods = bit ? round(passed / period) : 1;
            CHECK(!bit || fabs(passed - periods * period) <= 2 * periods + 2e-8 * passed); /* edges have whole ps */
            same = same && periods == 1;
            rise = e[i].at;
            continue;
        }
        double length = (double)(e[i].at - rise);
        bool one = fabs(length - best(t, t.one)) < fabs(length - best(t, t.zero));
        CHECK_NEAR(length, best(t, one ? t.one : t.zero), tolerance(t));
        same = same && bit < 8 * n && one == (bytes[bit / 8] >> (7 - bit % 8) & 1);
        bit++;
    }
    CHECK(bit < 2 || fabs(period - best(t, t.period)) <= tolerance(t));
    CHECK((double)bench_now(b) >= (double)rise + period - 1);
    CHECK(bench_drives(b, o.pin) == NH_LOW);
    return same && bit == 8 * n;
}

static uint32_t seed = 1;
static uint8_t bytes[DATA];
static void any_bytes(int n) {
    for (int i = 0; i < n; i++)
        bytes[i] = (uint8_t)random_below(&seed, 256);
    put_data(bytes, n);
}

/* ---------------------------------------------------------------- the pulses */

static void no_other_moves(output o) {
    for (int i = 0; i < 20; i++)
        CHECK(i == o.pin || edges_of(i, ordered, NH_NEVER) == 0);
}

/* Each line of package.nhl */
TEST(every_output) {
    const output *list;
    int n = all_outputs(&list);
    CHECK(n == 39);
    for (const output *o = list; o < list + n; o++) {
        board(o->remap);
        any_bytes(3);
        CHECK(pulses(*o, 3, lamps) == OK && reads(*o, bytes, 3, lamps));
        no_other_moves(*o);
        rig_end();
    }
}

/* Shorter and longer than the ring, one call after the other, with the oscillator at its
 * edges. Besides the pulses a call takes 80 us at the most. */
TEST(any_length) {
    static const int sizes[] = {1, 2, 7, 8, 9, 15, 16, 17, 24, 100, DATA};
    for (int c = -1; c <= 1; c++) {
        clock_error = 0.022 * c;
        board(0);
        for (unsigned i = 0; i < sizeof sizes / sizeof *sizes; i++) {
            any_bytes(sizes[i]);
            order_pulses(strip, sizes[i], lamps);
            nh_time from = reaches("hal_pulses");
            CHECK(result() == OK && reads(strip, bytes, sizes[i], lamps));
            CHECK((double)(bench_now(b) - from) < 8 * sizes[i] * best(lamps, lamps.period) + 80e6);
        }
        rig_end();
    }
    clock_error = 0;
}

TEST(any_times) {
    static const times list[] = {
        {250, 500, 800},          {11, 780, 800},          {5300, 100, 1365000},
        {5320, 1000, 9000},       {40000, 20000, 100000},  {300000, 100000, 1000000},
        {2000, 5000, 3000000},    {50000, 200000, 700000}, {50000000, 99000000, 100000000},
        {10000, 3000, 100000000},
    };
    board(0);
    for (unsigned i = 0; i < sizeof list / sizeof *list; i++) {
        int n = list[i].period > 10000000 ? 1 : list[i].period > 10000 ? 12 : 64;
        any_bytes(n);
        uint64_t before = instructions();
        CHECK(pulses(strip, n, list[i]) == OK && reads(strip, bytes, n, list[i]));
        /* The core sleeps through what takes long. */
        CHECK(list[i].period < 100000000 || instructions() - before < 400000);
    }
}

/* What the timer cannot do is refused before anything moves. */
TEST(impossible_times) {
    static const times list[] = {{350, 650, 799},    {350, 650, 100000001}, {0, 0, 0},       {900, 100, 899},
                                 {100, 900, 899},    {10, 500, 1000},       {500, 10, 1000}, {700, 700, 100000000},
                                 {1, 2, 4000000000}, {4000000000, 1, 1000}};
    board(0);
    for (unsigned i = 0; i < sizeof list / sizeof *list; i++) {
        CHECK(pulses(strip, 3, list[i]) == ERANGE);
        no_other_moves((output){-1, 0, 0, 0, 0});
        CHECK(bench_drives(b, strip.pin) == NH_Z);
    }
    CHECK(pulses(strip, 1 << 28, lamps) == ERANGE);
}

/* A pulse may be nothing, or the whole period: then the bits are levels. */
TEST(levels) {
    static const times t = {0, 1000, 1000};
    board(0);
    put_data("\xa3\x0f\x81", 3);
    CHECK(pulses(strip, 3, t) == OK);
    /* 1010 0011 0000 1111 1000 0001 */
    static const int turns[] = {0, 1, 2, 3, 6, 8, 12, 17, 23, 24};
    nh_time first = edge_of(strip.pin, true, ordered, 0);
    CHECK(edges_of(strip.pin, ordered, NH_NEVER) == 10);
    for (int i = 0; i < 10; i++)
        CHECK_TIME(edge_of(strip.pin, !(i & 1), first, i / 2) - first, turns[i] * NH_US, 2);
}

/* hal_pulses_from() gets each byte once, in order. */
TEST(from_a_function) {
    board(0);
    for (int n = 1; n < 40; n += 7) {
        any_bytes(n);
        set(symbol("argument") + 4 * 4, lamps.one);
        set(symbol("argument") + 4 * 5, lamps.period);
        ordered = bench_now(b);
        order(CALL_PULSES_FROM, pin_code(strip.pin), output_code(strip), (uint32_t)n, lamps.zero);
        CHECK(result() == OK);
        for (int i = 0; i < n; i++)
            bytes[i] ^= 0xff;
        CHECK(reads(strip, bytes, n, lamps));
    }
}

/* ---------------------------------------------------------------- interrupts */

/* As hal_mcu.h says, in us */
static uint32_t allowed(times t) {
    return 40 * t.period / 1000;
}

static void interrupt(uint32_t us) {
    put_word_of("busy", us);
    pend(INTERRUPT);
}

/* The core is away as much as hal_mcu.h allows, and besides a serial line sends without a
 * pause. */
TEST(interrupts) {
    board(0);
    call(CALL_UART_INIT, pin_code(PIN_PD5), pin_code(PIN_PD6), 115200, 0);
    int hits = 0;
    for (int i = 0; i < 40; i++) {
        times t = i % 2 ? shortest : lamps;
        any_bytes(60);
        uint8_t noise[8];
        for (int k = 0; k < 8; k++)
            noise[k] = (uint8_t)random_below(&seed, 256);
        if (line_is_idle())
            line_sends(PIN_PD6, 1e12 / 115200, noise, 8);
        order_pulses(strip, 60, t);
        reaches("hal_pulses");
        run_for(random_below(&seed, 100) * NH_US);
        while (!is_done()) {
            uint32_t us = 1 + random_below(&seed, allowed(t));
            interrupt(us);
            hits++;
            run_for((us + (us < 10 ? 10 : us) + random_below(&seed, 40)) * NH_US);
        }
        CHECK(result() == OK && reads(strip, bytes, 60, t));
    }
    CHECK(hits > 200);
}

/* The longest one, at every phase */
TEST(interrupt_at_any_cycle) {
    board(0);
    any_bytes(24);
    for (uint32_t cycle = 0; cycle < 8 * 62; cycle += 5) {
        order_pulses(strip, 24, lamps);
        reaches("hal_pulses");
        run_for(120 * NH_US + cycle * NH_US / 48);
        interrupt(allowed(lamps));
        CHECK(result() == OK && reads(strip, bytes, 24, lamps));
    }
}

/* Longer ones: either the pulses are right all the same, or it says that they are not. Even
 * then each is a whole one, and the next call works again. */
TEST(too_long) {
    board(0);
    int late = 0;
    for (int i = 0; i < 100; i++) {
        any_bytes(24);
        order_pulses(strip, 24, lamps);
        reaches("hal_pulses");
        run_for(random_below(&seed, 300) * NH_US);
        interrupt(40 + random_below(&seed, 700));
        int e = result();
        CHECK(reads(strip, bytes, 24, lamps) ? e == OK || e == ELATE : e == ELATE);
        late += e == ELATE;
        CHECK(pulses(strip, 24, lamps) == OK && reads(strip, bytes, 24, lamps));
    }
    CHECK(late > 20 && late < 90);
}

/* ---------------------------------------------------------------- neighbours */

static void pwm(output o, uint32_t hertz, uint32_t permille) {
    call(CALL_PWM_SET, pin_code(o.pin), output_code(o), hertz, permille);
}

/* Every pulse has its length, and from one to the next it is a period, or longer when a call
 * was in between. Returns how often it was longer. */
static int gaps(output o, nh_time from, double period, double high, double most) {
    int longer = 0;
    nh_time rise = edge_of(o.pin, true, from, 0);
    for (nh_time next; rise != NH_NEVER; rise = next) {
        nh_time fall = edge_of(o.pin, false, rise, 0);
        next = edge_of(o.pin, true, rise + 1, 0);
        if (next == NH_NEVER)
            break;
        CHECK_NEAR((double)(fall - rise), high * 1e12, 2 + high * 2e4);
        double passed = (double)(next - rise) / 1e12;
        bool same = fabs(passed - period) < 1e-11 + period * 2e-8;
        CHECK(same || (passed > period && passed < most));
        longer += !same;
    }
    return longer;
}

/* Two outputs of the same timer rest while the pulses are sent, and then they go on. The
 * other timer has nothing to do with it. */
TEST(neighbours) {
    board(0);
    pwm(buzz, 4000, 250);
    pwm(other, 4000, 600);
    pwm(slow, 400, 700);
    run_for(3 * NH_MS);
    nh_time from = bench_now(b);
    for (int i = 0; i < 200; i++) {
        int n = 1 + (int)random_below(&seed, 30);
        any_bytes(n);
        CHECK(pulses(strip, n, lamps) == OK && reads(strip, bytes, n, lamps));
        nh_time first = edge_of(strip.pin, true, ordered, 0);
        nh_time over = first + (nh_time)(8 * n * best(lamps, lamps.period));
        CHECK(edges_of(buzz.pin, first, over) == 0);
        CHECK(bench_now(b) - over < 15 * NH_US);
        run_for(NH_MS + random_below(&seed, 2000) * NH_US / 7);
    }
    run_for(5 * NH_MS);
    double most = 250e-6 + 30 * 8 * 1.3e-6 + 100e-6;
    CHECK(gaps(buzz, from, 250e-6, 62.5e-6, most) == 200);
    CHECK(gaps(other, from, 250e-6, 150e-6, most) == 200);
    CHECK(gaps(slow, from, 2.5e-3, 1.75e-3, 0) == 0);
}

/* A slow neighbour, whose period ends first. The core sleeps until then. */
TEST(slow_neighbour) {
    board(0);
    pwm(buzz, 1, 500);
    run_for(100 * NH_MS);
    any_bytes(4);
    uint64_t before = instructions();
    CHECK(pulses(strip, 4, lamps) == OK && reads(strip, bytes, 4, lamps));
    CHECK(instructions() - before < 400000);
    nh_time first = edge_of(buzz.pin, true, 0, 0), second = edge_of(buzz.pin, true, 0, 1);
    CHECK(edges_of(buzz.pin, 0, NH_NEVER) == 3);
    CHECK_TIME(edge_of(buzz.pin, false, 0, 0) - first, 500 * NH_MS, 16 * NH_US); /* a step at 1 Hz */
    /* In between lie the pulses. */
    CHECK(edge_of(strip.pin, true, 0, 0) >= first + NH_S - NH_US && second > edge_of(strip.pin, false, 0, 31));
}

/* The output itself had a square wave and gets it back; a parked one stays parked. */
TEST(on_a_running_output) {
    board(0);
    pwm(strip, 2000, 500);
    pwm(buzz, 2000, 0);
    run_for(2 * NH_MS);
    any_bytes(9);
    nh_time before = bench_now(b);
    CHECK(pulses(strip, 9, lamps) == OK);
    nh_time after = bench_now(b);
    run_for(5 * NH_MS);
    /* Whole pulses of the square wave, then the data, then whole ones again: the first has
     * begun when the call returns. */
    nh_time rise = edge_of(strip.pin, true, before, 0), fall = edge_of(strip.pin, false, rise, 0);
    while (fall - rise > NH_US) {
        CHECK_TIME(fall - rise, 250 * NH_US, 10);
        rise = edge_of(strip.pin, true, fall, 0), fall = edge_of(strip.pin, false, rise, 0);
    }
    CHECK(edges_of(strip.pin, rise, after) == 2 * 8 * 9 + 1);
    CHECK(edges_of(strip.pin, after, NH_NEVER) >= 19 && gaps(strip, after, 500e-6, 250e-6, 0) == 0);
    CHECK(edges_of(buzz.pin, 0, NH_NEVER) == 0);
}

/* Without bytes the output is low, and nobody else notices. */
TEST(nothing_to_send) {
    board(0);
    CHECK(pulses(strip, 0, lamps) == OK);
    CHECK(bench_drives(b, strip.pin) == NH_LOW && edges_of(strip.pin, 0, NH_NEVER) == 0);
    any_bytes(5);
    CHECK(pulses(strip, 5, lamps) == OK && reads(strip, bytes, 5, lamps));
    pwm(buzz, 4000, 250);
    run_for(NH_MS);
    nh_time from = bench_now(b);
    for (int i = 0; i < 10; i++) {
        CHECK(pulses(strip, 0, lamps) == OK && pulses(other, 0, lamps) == OK);
        run_for(random_below(&seed, 900) * NH_US);
    }
    CHECK(edges_of(strip.pin, from, NH_NEVER) == 0 && bench_drives(b, other.pin) == NH_LOW);
    CHECK(gaps(buzz, from, 250e-6, 62.5e-6, 0) == 0);
}

/* It gets by with what link.ld leaves at least, the interrupts of the HAL included. */
TEST(stack) {
    board(0);
    call(CALL_UART_INIT, pin_code(PIN_PD5), pin_code(PIN_PD6), 115200, 0);
    for (int i = 0; i < 10; i++) {
        any_bytes(100);
        if (line_is_idle())
            line_sends(PIN_PD6, 1e12 / 115200, bytes, 20);
        CHECK(pulses(strip, 100, lamps) == OK && reads(strip, bytes, 100, lamps));
    }
    CHECK(stack_used() <= 256);
}

/* The model wakes up for the edges and for what the DMA fetches. */
TEST(wake_ups) {
    board(0);
    any_bytes(100);
    int before = rig_wakes();
    CHECK(pulses(strip, 100, lamps) == OK);
    CHECK(rig_wakes() - before < 800 * 4 + 50);
}

int main(int argc, char **argv) {
    calls_begin(argc, argv);
    CHECK(firmware[3] && package);
    RUN(every_output);
    RUN(any_length);
    RUN(any_times);
    RUN(impossible_times);
    RUN(levels);
    RUN(from_a_function);
    RUN(on_a_running_output);
    RUN(nothing_to_send);
    RUN(stack);
    RUN(wake_ups);
    for (int lag = 0; lag < 2; lag++) {
        rig_lag(lag);
        RUN(interrupts);
        RUN(interrupt_at_any_cycle);
        RUN(too_long);
        RUN(neighbours);
        RUN(slow_neighbour);
    }
    puts("ok");
}
