/* The time base of the HAL, waiting, and sleeping. */
#include "calls.h"

#include <stdio.h>

#define CYCLES(n) ((n) * 1e12 / 48e6)              /* ps, at the nominal clock */
static const double errors[] = {-0.022, 0, 0.022}; /* DS table 3-11 */

/* The board with its oscillator off by so much. */
static void board_with(double error) {
    rig_new(firmware[0]);
    bench_stimulus(b, STIM_CLOCK_ERROR, error);
    bench_power(b, true);
    reaches("main");
}

TEST(clock) {
    for (int i = 0; i < 3; i++) {
        board_with(errors[i]);
        CHECK_NEAR(rig_hertz(), 48e6 * (1 + errors[i]), 10);
        CHECK(rig_wait() == 1);
        CHECK((get(RCC_CTLR) >> 3 & 31) == 0x10); /* what the factory wrote at 0x1ffff7d4 */
    }
}

/* What hal_millis() and hal_micros() say against the time outside. */
TEST(clocks_of_the_program) {
    uint32_t seed = 1;
    for (int i = 0; i < 3; i++) {
        board_with(errors[i]);
        double factor = (1 + errors[i]) / 1e6, first = 0;
        for (int n = 0; n < 60; n++) {
            order(CALL_MICROS, 0, 0, 0, 0);
            double at = (double)reaches("hal_micros") * factor;
            CHECK(run_until(is_done, NH_MS));
            double off = word_of("result", 0) - at;
            first = n ? first : off;
            CHECK_NEAR(off, first, 1.5);
            uint32_t ms = call(CALL_MILLIS, 0, 0, 0, 0);
            CHECK_NEAR(ms + 0.5, ((double)bench_now(b) * factor + first) / 1e3, 0.51);
            run_for(random_below(&seed, 40000) * NH_US);
        }
    }
}

TEST(delays) {
    static const uint32_t list[] = {0, 1, 2, 10, 100, 999, 7000};
    for (int i = 0; i < 3; i++) {
        board_with(errors[i]);
        for (unsigned n = 0; n < sizeof list / sizeof *list; n++) {
            order(CALL_DELAY_US, list[n], 0, 0, 0);
            nh_time from = reaches("hal_delay_us");
            CHECK(run_until(is_done, NH_S));
            double us = (double)(bench_now(b) - from) / 1e6 * (1 + errors[i]);
            /* A tick in between may take 3 us. */
            CHECK(us >= list[n] && us < list[n] + 5);
        }
    }
}

TEST(sleeping) {
    board_on(firmware[0]);
    static const uint32_t list[] = {0, 1, 2, 10, 500};
    for (unsigned n = 0; n < sizeof list / sizeof *list; n++) {
        order(CALL_SLEEP_MS, list[n], 0, 0, 0);
        nh_time from = reaches("hal_sleep_ms");
        set(STK_CMPLR, get(STK_CNTL) + 4800); /* begins 0.1 ms before a tick */
        uint64_t before = instructions();
        int wakes = rig_wakes();
        CHECK(run_until(is_done, 10 * NH_S));
        double ms = (double)(bench_now(b) - from) / 1e9;
        CHECK(ms >= list[n] && ms < list[n] + 1.1);
        /* It really sleeps: little is executed, and the model has nothing to do but the tick. */
        CHECK(instructions() - before < 200 * (list[n] + 1) + 100);
        CHECK(rig_wakes() - wakes <= 3 * ((int)list[n] + 1) + 3);
    }
}

/* main() goes round once per tick, not more often. */
static bool sleeps(void) {
    return cpu()->asleep;
}
static bool in_the_flash(void) {
    return !cpu()->asleep && cpu()->pc < 0x20000000;
}

/* The manuals do not ask for it, but WCH's __WFE() sleeps in RAM and stays there for 19
 * passes of a loop at 48 MHz, before the core fetches from the flash again. */
TEST(sleeps_away_from_the_flash) {
    board_on(firmware[0]);
    order(CALL_SLEEP_MS, 2, 0, 0, 0);
    CHECK(run_until(sleeps, 2 * NH_MS));
    CHECK(cpu()->pc >= 0x20000000);
    uint64_t before = instructions();
    CHECK(run_until(in_the_flash, 2 * NH_MS));
    CHECK(instructions() - before >= 19 * 2);
}

TEST(idle) {
    board_on(firmware[0]);
    uint32_t before = word_of("rounds", 0);
    run_for(500 * NH_MS);
    CHECK_NEAR(word_of("rounds", 0) - before, 500, 1);
}

/* Interrupts off for longer than a tick, and sleeping nevertheless. */
TEST(interrupts_off) {
    board_on(firmware[0]);
    nh_time from = bench_now(b);
    uint32_t start = call(CALL_MILLIS, 0, 0, 0, 0);
    CHECK_NEAR(call(CALL_INTERRUPTS, 1500, 0, 0, 0), 1.5, 1);
    CHECK_NEAR(call(CALL_INTERRUPTS, 60000, 0, 0, 0), 60, 1);
    CHECK_NEAR(call(CALL_IDLE_MASKED, 40, 0, 0, 0), 40, 1);
    double ms = (double)(bench_now(b) - from) / 1e9;
    CHECK_NEAR(call(CALL_MILLIS, 0, 0, 0, 0) - start, ms, 2);
}

/* hal_millis() after 2^32 ms, hal_micros() after 2^32 us, SysTick after 2^32 cycles. */
TEST(wrap_around) {
    board_on(firmware[0]);
    put_word_of("milliseconds", 0u - 10);
    order(CALL_SLEEP_MS, 25, 0, 0, 0);
    nh_time from = reaches("hal_sleep_ms");
    CHECK(run_until(is_done, NH_S));
    CHECK_NEAR((double)(bench_now(b) - from) / 1e9, 25.5, 0.6);
    CHECK_NEAR(call(CALL_MILLIS, 0, 0, 0, 0), 17, 2);

    put_word_of("milliseconds", 4294960);
    uint32_t before = call(CALL_MICROS, 0, 0, 0, 0);
    run_for(8 * NH_MS);
    uint32_t after = call(CALL_MICROS, 0, 0, 0, 0);
    CHECK_NEAR(after - before, 8500, 1100);
    CHECK(after < before);

    from = bench_now(b);
    set(STK_CNTL, 0u - 200000);
    set(STK_CMPLR, 0u - 160000);
start:
    before = call(CALL_MILLIS, 0, 0, 0, 0);
    run_for(20 * NH_MS);
    CHECK_NEAR(call(CALL_MILLIS, 0, 0, 0, 0) - before, 20.5, 1.6);
    if (get(STK_CNTL) > 1u << 31)
        goto start;
    CHECK(bench_now(b) - from < 60 * NH_MS);
}

/* A tick at any moment around falling asleep wakes the core or keeps it awake. */
TEST(no_tick_is_missed) {
    board_on(firmware[0]);
    for (uint32_t n = 0; n < 400; n++) {
        nh_time from = reaches("hal_idle");
        set(STK_CMPLR, get(STK_CNTL) + 1 + n);
        CHECK(reaches("hal_idle") - from < CYCLES(n) + 60 * NH_US);
    }
}

int main(int argc, char **argv) {
    calls_begin(argc, argv);
    for (int lag = 0; lag < 2; lag++) {
        rig_lag(lag);
        RUN(clock);
        RUN(clocks_of_the_program);
        RUN(delays);
        RUN(sleeping);
        RUN(sleeps_away_from_the_flash);
        RUN(idle);
        RUN(interrupts_off);
        RUN(wrap_around);
        RUN(no_tick_is_missed);
    }
    puts("ok");
}
