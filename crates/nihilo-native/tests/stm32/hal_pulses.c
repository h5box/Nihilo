/* hal_pulses() of hal.h: every bit has the length that was asked for, on a pin of every timer and whatever
 * interrupts do; one that takes too long is noticed; other outputs of the timer go on afterwards. */
#include "program.h"

#include <math.h>
#include <string.h>

#ifdef STM32G031
#define HERTZ 64e6   /* of a timer */
enum { SHORT = 16 }; /* ns, one cycle */
#elif defined STM32F405
#define HERTZ 84e6 /* of TIM2 to TIM5 */
enum { SHORT = 12 }; /* ns, one cycle */
#define CORE_HERTZ 168e6
/* TIM1 and TIM8 count twice as fast. */
#define HERTZ_AT(pin) ((pin) == PIN_PA8 || (pin) == PIN_PB13 || (pin) == PIN_PC8 ? CORE_HERTZ : HERTZ)
#else
#define HERTZ 170e6 /* of a timer */
enum { SHORT = 6 }; /* ns, one cycle */
#endif
#ifndef CORE_HERTZ
#define CORE_HERTZ HERTZ
#define HERTZ_AT(pin) HERTZ
#endif

typedef struct {
    uint32_t zero, one, period; /* ns */
} times;
/* What WS2812B lamps take, and the shortest period there is */
static const times lamps = {350, 650, 1300}, shortest = {250, 500, 800};

typedef struct {
    hal_pwm out;
    int pin;
} output;
static const output strip = {HAL_PWM(PB4, TIM3, 1, 0), PIN_PB4}, beside = {HAL_PWM(PB5, TIM3, 2, 0), PIN_PB5};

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
    double hertz = HERTZ_AT(o.pin), divider = ceil((t.period * (hertz / 1e9) + 0.5 - 1) / 65535);
    double step = 1e12 / hertz * (divider < 1 ? 1 : divider);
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

static void every_timer(void) {
    static const output list[] = {
#ifdef STM32G031
        {HAL_PWM(PA8, TIM1, 1, 0), PIN_PA8},  {HAL_PWM(PA1, TIM2, 2, 0), PIN_PA1},  {HAL_PWM(PB4, TIM3, 1, 0), PIN_PB4},
        {HAL_PWM(PA6, TIM16, 1, 0), PIN_PA6}, {HAL_PWM(PA7, TIM17, 1, 0), PIN_PA7}, {HAL_PWM(PA7, TIM1, 1, 1), PIN_PA7},
#elif defined STM32F405
        {HAL_PWM(PA8, TIM1, 1, 0), PIN_PA8},   {HAL_PWM(PA1, TIM2, 2, 0), PIN_PA1}, {HAL_PWM(PB4, TIM3, 1, 0), PIN_PB4},
        {HAL_PWM(PB6, TIM4, 1, 0), PIN_PB6},   {HAL_PWM(PA3, TIM5, 4, 0), PIN_PA3}, {HAL_PWM(PC8, TIM8, 3, 0), PIN_PC8},
        {HAL_PWM(PB13, TIM1, 1, 1), PIN_PB13},
#else
        {HAL_PWM(PA8, TIM1, 1, 0), PIN_PA8},   {HAL_PWM(PA1, TIM2, 2, 0), PIN_PA1},
        {HAL_PWM(PB4, TIM3, 1, 0), PIN_PB4},   {HAL_PWM(PB6, TIM4, 1, 0), PIN_PB6},
        {HAL_PWM(PB9, TIM8, 3, 0), PIN_PB9},   {HAL_PWM(PA2, TIM15, 1, 0), PIN_PA2},
        {HAL_PWM(PA6, TIM16, 1, 0), PIN_PA6},  {HAL_PWM(PA7, TIM17, 1, 0), PIN_PA7},
        {HAL_PWM(PB13, TIM1, 1, 1), PIN_PB13},
#ifdef BIG
        {HAL_PWM(PA3, TIM5, 4, 0), PIN_PA3},   {HAL_PWM(PC2, TIM20, 2, 0), PIN_PC2},
#endif
#endif
    };
    for (size_t i = 0; i < sizeof list / sizeof *list; i++) {
        program_start();
        any_bytes(5);
        CHECK(sends(list[i], bytes, 5, lamps) == HAL_OK && reads(list[i], bytes, 5, lamps));
    }
}

/* Shorter and longer than the ring, one call after the other */
static void any_length(void) {
    static const size_t sizes[] = {1, 2, 15, 16, 17, 31, 32, 33, 48, 100, 300};
    program_start();
    for (size_t i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        any_bytes(sizes[i]);
        CHECK(sends(strip, bytes, sizes[i], lamps) == HAL_OK && reads(strip, bytes, sizes[i], lamps));
        CHECK((double)(bench_now(b) - ordered) < 8.0 * (double)sizes[i] * 1300e3 + 60e6);
    }
}

static void any_times(void) {
    static const times list[] = {
        {250, 500, 800},        {SHORT, 780, 800},         {200, 800, 385000},    {5320, 1000, 9000},
        {40000, 20000, 100000}, {300000, 100000, 1000000}, {2000, 5000, 3000000}, {50000000, 99000000, 100000000}};
    for (size_t i = 0; i < sizeof list / sizeof *list; i++) {
        size_t n = list[i].period > 10000000 ? 1 : list[i].period > 10000 ? 12 : 64;
        program_start();
        any_bytes(n);
        CHECK(sends(strip, bytes, n, list[i]) == HAL_OK && reads(strip, bytes, n, list[i]));
    }
}

/* What the timer cannot do is refused before anything moves. */
static void impossible(void) {
    static const times list[] = {{350, 650, 799},    {350, 650, 100000001}, {0, 0, 0},      {900, 100, 899},
                                 {100, 900, 899},    {2, 500, 1000},        {500, 2, 1000}, {700, 700, 100000000},
                                 {1, 2, 4000000000}, {4000000000, 1, 1000}};
    program_start();
    for (size_t i = 0; i < sizeof list / sizeof *list; i++)
        CHECK(sends(strip, bytes, 3, list[i]) == HAL_ERANGE);
    CHECK(sends(strip, bytes, (size_t)1 << 28, lamps) == HAL_ERANGE);
#ifdef STM32F405 /* a timer without DMA */
    CHECK(sends((output){HAL_PWM(PB8, TIM10, 1, 0), PIN_PB8}, bytes, 3, lamps) == HAL_ERANGE);
    CHECK(sends((output){HAL_PWM(PB15, TIM12, 2, 0), PIN_PB15}, bytes, 3, lamps) == HAL_ERANGE);
#endif
    CHECK(bench_drives(b, strip.pin) == NH_Z);
    CHECK(sends(strip, bytes, 0, lamps) == HAL_OK);
    CHECK(bench_drives(b, strip.pin) == NH_LOW);
}

/* A pulse may be nothing, or the whole period: then the bits are levels. */
static void levels(void) {
    program_start();
    CHECK(sends(strip, bytes, 0, lamps) == HAL_OK); /* so that it is low already */
    CHECK(sends(strip, (const uint8_t *)"\xa3\x0f\x81", 3, (times){0, 1000, 1000}) == HAL_OK);
    /* 1010 0011 0000 1111 1000 0001 */
    static const int turns[] = {0, 1, 2, 3, 6, 8, 12, 17, 23, 24};
    const bench_edge *e;
    int all = bench_edges(b, &e), k = 0;
    nh_time first = 0;
    for (int i = 0; i < all; i++) {
        if (e[i].pin != strip.pin || e[i].at < ordered)
            continue;
        first = k ? first : e[i].at;
        CHECK(k < 10 && e[i].high == !(k & 1));
        CHECK_NEAR((double)(e[i].at - first), turns[k] * 1e6, 10);
        k++;
    }
    CHECK(k == 10);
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
        program_works((uint32_t)((double)slow.away * CORE_HERTZ / 1e12));
    return bytes[i];
}

/* What the header promises, 100 pulses, at the place in the ring where it hurts most and elsewhere; and a
 * whole ring and more, which must be noticed. */
static void late(void) {
    for (int i = 0; i < 80; i += 3) {
        program_start();
        any_bytes(100);
        int state = 0;
        slow.taken = 32 + i % 68, slow.away = 100 * 800 * NH_NS;
        ordered = bench_now(b);
        CHECK(hal_pulses_from(strip.out, slowly, &state, 100, shortest.zero, shortest.one, shortest.period) == HAL_OK);
        CHECK(state == 100 && reads(strip, bytes, 100, shortest));
    }
    for (int i = 32; i < 100; i += 5) {
        for (int halves = 2; halves < 7; halves++) {
            program_start();
            int state = 0;
            slow.taken = i, slow.away = (nh_time)(halves * 128 + 3) * 800 * NH_NS;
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
    /* The pulse that was under way ends in time; then nothing until it is over. */
    const bench_edge *e;
    int all = bench_edges(b, &e);
    nh_time last = 0, began = 0;
    for (int i = 0; i < all && e[i].at < over - 10 * NH_US; i++)
        if (e[i].pin == beside.pin) {
            last = e[i].at;
            if (e[i].high)
                began = e[i].at;
            else if (began)
                CHECK_NEAR((double)(e[i].at - began), 15e6, 1e4);
        }
    CHECK(last < ordered + 50 * NH_US);
    CHECK_NEAR(length_after(beside.pin, over - 5 * NH_US, &rise), 15e6, 1e4);
    CHECK_NEAR(length_after(strip.pin, over + 60 * NH_US, &rise), 35e6, 1e4);
}

int main(void) {
    RUN(every_timer);
    RUN(any_length);
    RUN(any_times);
    RUN(impossible);
    RUN(levels);
    RUN(late);
    RUN(others_go_on);
    return verdict();
}
