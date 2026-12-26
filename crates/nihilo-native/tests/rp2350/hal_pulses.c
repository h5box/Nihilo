/* hal_pulses() of hal.h: every bit has the length that was asked for, on every kind of pin and whatever interrupts
 * do; one that takes too long is noticed; other outputs of the slice never notice, and `out` goes on afterwards. */
#include "program.h"

#include <math.h>
#include <string.h>

#define CYCLE (1e12 / RIG_HERTZ) /* ps */

/* Nearest whole ns */
#define NS_OF(cycles) ((uint32_t)((cycles) * (CYCLE / 1e3) + 0.5))

typedef struct {
    uint32_t zero, one, period; /* ns */
} times;
/* What WS2812B lamps take, and the shortest period there is */
static const times lamps = {350, 650, 1300}, shortest = {250, 500, 800};

typedef struct {
    hal_pwm out;
    int pin;
} output;
static const output strip = {{HAL_GPIO16}, PIN_GPIO16}, beside = {{HAL_GPIO17}, PIN_GPIO17};

static nh_time ordered; /* the last call */

static int sends(output o, const uint8_t *bytes, size_t n, times t) {
    ordered = bench_now(b);
    return hal_pulses(o.out, bytes, n, t.zero, t.one, t.period);
}

/* Since the last call every pulse on the pin was a whole one, they came at whole periods, and the last
 * one is over. Returns whether they say `bytes`. */
static bool reads(output o, const uint8_t *bytes, size_t n, times t) {
    const bench_edge *e;
    int all = bench_edges(b, &e);
    size_t bit = 0;
    double shorter = t.zero < t.one ? t.zero : t.one;
    double step = CYCLE * ceil(round(shorter * (RIG_HERTZ / 1e9)) / 1024);
    double period = round(t.period * 1e3 / step) * step;
    nh_time first = 0, rise = 0;
    bool same = true;
    for (int i = 0; i < all; i++) {
        if (e[i].pin != o.pin || e[i].at < ordered)
            continue;
        if (e[i].high) {
            first = bit ? first : e[i].at;
            double at = (double)(e[i].at - first) / period;
            CHECK_NEAR(at, round(at), 0.001);
            same = same && bit == (size_t)round(at);
            rise = e[i].at;
            continue;
        }
        if (!rise) /* nothing had driven it so far */
            continue;
        double length = (double)(e[i].at - rise);
        bool one = fabs(length - t.one * 1e3) < fabs(length - t.zero * 1e3);
        CHECK_NEAR(length, (one ? t.one : t.zero) * 1e3, step / 2 + 2);
        same = same && bit < 8 * n && one == (bytes[bit / 8] >> (7 - bit % 8) & 1);
        bit++;
    }
    CHECK_NEAR(period, t.period * 1e3, step / 2 + 2);
    CHECK((double)bench_now(b) >= (double)first + 8 * n * period - 10);
    CHECK(bench_drives(b, o.pin) == NH_LOW);
    return same && bit == 8 * n;
}

static uint32_t seed = 1;
static uint8_t bytes[300];
static void any_bytes(size_t n) {
    for (size_t i = 0; i < n; i++)
        bytes[i] = (uint8_t)random_below(&seed, 256);
}

static void every_pin(void) {
    static const output list[] = {{{HAL_GPIO0}, PIN_GPIO0},   {{HAL_GPIO7}, PIN_GPIO7},   {{HAL_GPIO15}, PIN_GPIO15},
                                  {{HAL_GPIO20}, PIN_GPIO20}, {{HAL_GPIO26}, PIN_GPIO26}, {{HAL_GPIO29}, PIN_GPIO29}};
    for (size_t i = 0; i < sizeof list / sizeof *list; i++) {
        program_start();
        output o = list[i];
        any_bytes(5);
        CHECK(sends(o, bytes, 5, lamps) == HAL_OK && reads(o, bytes, 5, lamps));
    }
}

/* Shorter and longer than what the FIFO holds, one call after the other */
static void any_length(void) {
    static const size_t sizes[] = {1, 2, 3, 4, 5, 35, 36, 37, 38, 39, 100, 300};
    program_start();
    for (size_t i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        any_bytes(sizes[i]);
        CHECK(sends(strip, bytes, sizes[i], lamps) == HAL_OK && reads(strip, bytes, sizes[i], lamps));
        CHECK((double)(bench_now(b) - ordered) < 8.0 * (double)sizes[i] * 1300e3 + 60e6);
    }
}

static void any_times(void) {
    /* Every length around the places where the program of the machine changes, and then the long ones */
    for (uint32_t cycles = 1; cycles < 110; cycles += cycles < 3 || (cycles > 30 && cycles < 38) ? 1 : 5) {
        uint32_t zero = NS_OF(cycles);
        for (uint32_t more = 0; more < 40; more += more < 3 || more > 28 ? 1 : 9) {
            uint32_t one = NS_OF(cycles + more);
            times t = {cycles % 2 ? one : zero, cycles % 2 ? zero : one, one + 40 > 800 ? one + 40 : 800};
            program_start();
            any_bytes(2);
            CHECK(sends(strip, bytes, 2, t) == HAL_OK && (!more || reads(strip, bytes, 2, t)));
        }
    }
    static const times list[] = {{250, 500, 800},        {7, 760, 800},
                                 {200, 800, 385000},     {5320, 1000, 9000},
                                 {40000, 20000, 100000}, {6827, 7000, 8000},
                                 {6834, 7000, 8000},     {300000, 100000, 1000000},
                                 {2000, 5000, 3000000},  {50000000, 99000000, 100000000}};
    for (size_t i = 0; i < sizeof list / sizeof *list; i++) {
        size_t n = list[i].period > 10000000 ? 1 : list[i].period > 10000 ? 12 : 64;
        program_start();
        any_bytes(n);
        CHECK(sends(strip, bytes, n, list[i]) == HAL_OK && reads(strip, bytes, n, list[i]));
    }
}

/* What the timer cannot do is refused before anything moves. */
static void impossible(void) {
    static const times list[] = {{350, 650, 799},    {350, 650, 100000001}, {0, 0, 0},
                                 {900, 100, 899},    {100, 900, 899},       {0, 500, 1000},
                                 {500, 3, 1000},     {350, 970, 1000},      {970, 350, 1000},
                                 {1, 2, 4000000000}, {4000000000, 1, 1000}};
    program_start();
    for (size_t i = 0; i < sizeof list / sizeof *list; i++)
        CHECK(sends(strip, bytes, 3, list[i]) == HAL_ERANGE);
    CHECK(sends(strip, bytes, (size_t)1 << 28, lamps) == HAL_ERANGE);
    CHECK(bench_drives(b, strip.pin) == NH_Z);
    CHECK(sends(strip, bytes, 0, lamps) == HAL_OK);
    CHECK(bench_drives(b, strip.pin) == NH_LOW);
}

/* ---------------------------------------------------------------- interrupts */

/* The core is away for `away` ps at a time, one behind the other; a byte comes from a function. */
static struct {
    nh_time after, away;
    int taken;
} slow;
static uint8_t slowly(void *state) {
    int i = (*(int *)state)++;
    if (i == slow.taken)
        program_works((uint32_t)((double)slow.away / CYCLE));
    return bytes[i];
}

/* What the header promises, 100 pulses, wherever it hits; and more than the
 * FIFO holds, which must be noticed. */
static void late(void) {
    for (int i = 0; i < 80; i += 3) {
        program_start();
        any_bytes(100);
        int state = 0;
        slow.taken = 20 + i, slow.away = 100 * 800 * NH_NS;
        ordered = bench_now(b);
        CHECK(hal_pulses_from(strip.out, slowly, &state, 100, shortest.zero, shortest.one, shortest.period) == HAL_OK);
        CHECK(state == 100 && reads(strip, bytes, 100, shortest));
    }
    for (int i = 36; i < 100; i += 5) {
        for (int pulses = 330; pulses < 1000; pulses += 211) {
            program_start();
            int state = 0;
            slow.taken = i, slow.away = (nh_time)pulses * 800 * NH_NS;
            CHECK(hal_pulses_from(strip.out, slowly, &state, 100, shortest.zero, shortest.one, shortest.period) ==
                  HAL_ELATE);
            /* And the next one is right again. */
            CHECK(sends(strip, bytes, 40, lamps) == HAL_OK && reads(strip, bytes, 40, lamps));
        }
    }
}

/* ------------------------------------------------------------- other outputs */

static double length_after(int pin, nh_time from, nh_time *rise) {
    const bench_edge *e;
    int all = bench_edges(b, &e);
    *rise = 0;
    for (int i = 0; i < all; i++) {
        if (e[i].pin != pin || e[i].at < from)
            continue;
        if (e[i].high)
            *rise = e[i].at;
        else if (*rise)
            return (double)(e[i].at - *rise);
    }
    return 0;
}

static void others_go_on(void) {
    program_start();
    hal_pwm_set(beside.out, 20000, 300);
    hal_pwm_set(strip.out, 20000, 700);
    program_runs(NH_MS);
    any_bytes(20);
    nh_time rise;
    CHECK(sends(strip, bytes, 0, lamps) == HAL_OK);
    program_runs(NH_MS);
    CHECK_NEAR(length_after(beside.pin, ordered, &rise), 15e6, 1e4);
    CHECK(sends(strip, bytes, 20, lamps) == HAL_OK);
    nh_time over = bench_now(b);
    program_runs(NH_MS);
    /* Nobody has told the other output. */
    const bench_edge *e;
    int all = bench_edges(b, &e), periods = 0;
    nh_time began = 0;
    for (int i = 0; i < all; i++) {
        if (e[i].pin != beside.pin || e[i].at < ordered)
            continue;
        if (!e[i].high && began)
            CHECK_NEAR((double)(e[i].at - began), 15e6, 1e4);
        if (e[i].high && began)
            CHECK_NEAR((double)(e[i].at - began), 50e6, 1e4);
        if (e[i].high)
            began = e[i].at, periods++;
    }
    CHECK(periods > 20);
    /* The pulse of `strip` that was under way was a whole one. */
    CHECK_NEAR(length_after(strip.pin, ordered - 45 * NH_US, &rise), 35e6, 1e4);
    CHECK_NEAR(length_after(strip.pin, over + 60 * NH_US, &rise), 35e6, 1e4);
}

int main(void) {
    RUN(every_pin);
    RUN(any_length);
    RUN(any_times);
    RUN(impossible);
    RUN(late);
    RUN(others_go_on);
    return verdict();
}
