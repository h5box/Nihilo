/* From power-on to main(), and every way back there: startup.c, link.ld, hal_init(),
 * hal_reset_reason() and the watchdog. */
#include "calls.h"

#include <stdio.h>

enum { POWER, PIN, WATCHDOG, SOFTWARE }; /* hal_reset_cause */

static void board_with(double slow_clock) {
    rig_new(firmware[0]);
    bench_stimulus(b, STIM_SLOW_CLOCK, slow_clock);
    bench_power(b, true);
}
static void board(void) {
    board_with(128000);
}

/* main() starts, for the reason expected. */
static void starts_after(uint32_t reason) {
    reaches("main");
    run_for(2 * NH_MS);
    CHECK(word_of("starts", 0) == 42 && word_of("rounds", 0) > 0);
    CHECK(call(CALL_RESET_REASON, 0, 0, 0, 0) == reason);
}

static void press(bool down) {
    bench_wire(b, PIN_PD7, down ? NH_LOW : NH_Z);
}

TEST(power_on) {
    board();
    nh_time ready = reaches("reset"), begins = reaches("main");
    CHECK_TIME(ready, 13.5 * NH_MS, NH_MS); /* DS table 3-4, tRSTTEMPO */
    CHECK(begins - ready < 500 * NH_US);
    CHECK_NEAR(rig_hertz(), 48e6, 100);
    CHECK(rig_wait() == 1);
    CHECK(call(CALL_MILLIS, 0, 0, 0, 0) <= 1);
    CHECK(call(CALL_RESET_REASON, 0, 0, 0, 0) == POWER);
}

TEST(reset_pin) {
    board();
    starts_after(POWER);
    for (int i = 0; i < 3; i++) {
        run_for(3 * NH_MS);
        press(true);
        run_for(NH_MS);
        press(false);
        starts_after(PIN);
        CHECK(call(CALL_MILLIS, 0, 0, 0, 0) < 5); /* a new life */
    }
}

/* A dip of the supply below the threshold counts as switching on, whatever was before. */
TEST(brown_out) {
    board();
    starts_after(POWER);
    press(true);
    run_for(NH_MS);
    press(false);
    starts_after(PIN);
    bench_power(b, false);
    run_for(NH_MS);
    bench_power(b, true);
    starts_after(POWER);
}

/* An interrupt nobody has a handler for, and a jump to nowhere: the program starts again. */
TEST(program_gone_wrong) {
    board();
    starts_after(POWER);
    set(PFIC_IENR1, BIT(V_EXTI));
    set(PFIC_IPSR1, BIT(V_EXTI));
    starts_after(SOFTWARE);
    order(CALL_NOWHERE, 0, 0, 0, 0);
    starts_after(SOFTWARE);
    fault("the program ran to 0x10000000, where there is no code");
    press(true);
    run_for(NH_MS);
    press(false);
    starts_after(PIN); /* the flags of the starts before are gone */
}

/* When main() returns the chip idles: time goes on, and bytes are received. */
TEST(return_from_main) {
    board();
    starts_after(POWER);
    bench_wire(b, PIN_PD6, NH_HIGH);
    call(CALL_UART_INIT, pin_code(PIN_PD5), pin_code(PIN_PD6), 115200, 0);
    order(CALL_RETURN, 0, 0, 0, 0);
    run_for(5 * NH_MS);
    uint32_t before = word_of("milliseconds", 0), rounds = word_of("rounds", 0);
    uint64_t instructions_before = instructions();
    line_sends(PIN_PD6, 1e12 / 115200, "abc", 3);
    run_for(100 * NH_MS);
    uint32_t passed = word_of("milliseconds", 0) - before;
    CHECK(passed >= 99 && passed <= 101 && word_of("rounds", 0) == rounds);
    CHECK((word_of("received", 0) & 0xff) == 3);
    CHECK(instructions() - instructions_before < 100 * 200);
}

/* -------------------------------------------------------------------- watchdog */

static bool is_new_start(void) {
    return word_of("starts", 0) == 41;
}

/* hal_mcu.h: not before the time asked for, whatever the oscillator does, and after half as much
 * again at the latest. */
TEST(watchdog_bites) {
    static const double clocks[] = {100e3, 128e3, 150e3};
    /* 437 ms are 4096 of the oscillator's cycles at one divider, one more than fit. */
    static const uint32_t times[] = {1, 3, 10, 437, 1000, 4000, 6900, 100000};
    for (int c = 0; c < 3; c++)
        for (int t = 0; t < 8; t++) {
            board_with(clocks[c]);
            starts_after(POWER);
            order(CALL_WATCHDOG_START, times[t], 0, 0, 0);
            nh_time from = reaches("hal_watchdog_start");
            CHECK(run_until(is_done, 5 * NH_MS));
            if (times[t] <= 10)
                order(CALL_LOOP, 0, 0, 0, 0); /* it hangs instead of having nothing to do */
            CHECK(run_until(is_new_start, 11 * NH_S));
            double ms = (double)(bench_now(b) - from) / NH_MS, least = times[t] < 6900 ? times[t] : 6900;
            CHECK(ms >= least && ms <= least * 1.5 + 2.5);
            starts_after(WATCHDOG);
            rig_end();
        }
}

TEST(watchdog_is_fed) {
    board_with(150e3);
    starts_after(POWER);
    call(CALL_WATCHDOG_START, 50, 0, 0, 0);
    for (int i = 0; i < 60; i++) {
        CHECK(word_of("starts", 0) == 42);
        call(CALL_WATCHDOG_FEED, 0, 0, 0, 0);
        run_for((nh_time)(46 + i % 3) * NH_MS); /* the call takes up to a millisecond more */
    }
    CHECK(run_until(is_new_start, 100 * NH_MS));
    starts_after(WATCHDOG);
    run_for(NH_S); /* after a reset it is off again */
    CHECK(word_of("starts", 0) == 42);
}

int main(int argc, char **argv) {
    calls_begin(argc, argv);
    for (int lag = 0; lag < 2; lag++) {
        rig_lag(lag);
        RUN(power_on);
        RUN(reset_pin);
        RUN(brown_out);
        RUN(program_gone_wrong);
        RUN(return_from_main);
        RUN(watchdog_is_fed);
    }
    rig_lag(false);
    RUN(watchdog_bites);
    puts("ok");
}
