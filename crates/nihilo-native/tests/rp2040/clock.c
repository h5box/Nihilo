/* clock.c - what the clocks of this chip have of their own, and the ticks of the watchdog that TIMER counts. DS 2.15,
 * 2.16, 4.6 and 4.7. */
#include "rig.h"

/* The ring oscillator, of which the DS says 6 MHz nominally, 2.17.1. */
TEST(starts_from_the_ring) {
    rig_start();
    CHECK_NEAR(rig_hertz(), 6e6, 1e3);
    CHECK(get(CLK_SYS_SELECTED) == BIT(0) && get(CLK_REF_SELECTED) == BIT(0));
    unreset(BIT(19));
    CHECK((get(SYSINFO_CHIP_ID) & 0xfff) == 0x927);
    CHECK(get(SIO_CPUID) == 0);
}

TEST(runs_from_the_crystal) {
    rig_start();
    rig_fast();
    CHECK_NEAR(rig_hertz(), 125e6, ROUNDED);
    set(CLK_SYS_DIV, 2 << 8 | 0x80); /* 8 bits behind the point */
    CHECK_NEAR(rig_hertz(), 50e6, ROUNDED);
    set(CLK_SYS_DIV, BIT(8));
    bench_stimulus(b, STIM_CLOCK_ERROR, 50e-6);
    run_for(NH_US);
    CHECK_NEAR(rig_hertz(), 125e6 * (1 + 50e-6), ROUNDED);
}

/* DS 2.16.3: STARTUP.DELAY counts 256 periods each; 0xc4 of them, the number after a reset, are 4.2 ms at 12 MHz. */
TEST(crystal_takes_its_time) {
    rig_start();
    set(XOSC_CTRL, 0xaa0);
    nh_time from = bench_now(b);
    on(XOSC_CTRL, 0xfab000);
    CHECK(wait_bits(XOSC_STATUS, BIT(31), BIT(31), 10 * NH_MS));
    CHECK_NEAR((double)(bench_now(b) - from) / NH_MS, 0xc4 * 256 / 12e3, 0.01);
}

/* FC0_SRC of DS 2.15.7, and 5 bits behind the point */
TEST(counts_clocks) {
    rig_start();
    rig_fast();
    set(FC0_REF_KHZ, 12000);
    set(FC0_INTERVAL, 10);
    static const struct {
        uint32_t source;
        double khz;
    } rows[] = {{1, 125e3}, {2, 48e3}, {3, 6e3}, {5, 12e3}, {8, 12e3}, {9, 125e3}, {10, 125e3}, {12, 48e3}};
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        set(FC0_SRC, rows[i].source);
        CHECK(wait_bits(FC0_STATUS, BIT(4), BIT(4), 10 * NH_MS));
        CHECK_NEAR(get(FC0_RESULT) / 32.0, rows[i].khz, 1);
    }
}

/* DS 2.15.3: 133 MHz, and 200 MHz with 1.15 V */
TEST(says_what_is_too_fast) {
    rig_start();
    rig_fast();
    enum { VREG = 0x40064000u };
    set(VREG, 12 << 4 | 1);
    set(CLK_SYS_CTRL, 0);
    set(CLK_PERI_CTRL, 0);
    set(PLL_SYS_ + 12, 5 << 16 | 2 << 12);
    set(CLK_SYS_CTRL, 1);
    CHECK_NEAR(rig_hertz(), 150e6, ROUNDED);
    no_fault();
    set(VREG, 11 << 4 | 1);
    expect_fault("clk_sys runs at 150 MHz");
}

/* DS 4.6: 64 bits of microseconds, which latch when the lower half is read, and four alarms. Nothing counts without
 * the ticks of the watchdog. */
TEST(timer) {
    rig_start();
    unreset(BIT(21));
    set(WATCHDOG_TICK, 0);
    uint32_t before = get(TIMER0_ + TIMERAWL);
    run_for(NH_MS);
    CHECK(get(TIMER0_ + TIMERAWL) == before);
    rig_fast();
    set(TIMER0_ + TIMELW, 0xfffffff0u);
    set(TIMER0_ + TIMEHW, 1);
    run_for(8 * NH_US);
    CHECK_NEAR(get(TIMER0_ + TIMERAWL), 0xfffffff8u, 1);
    uint32_t low = get(TIMER0_ + TIMELR);
    run_for(20 * NH_US);
    CHECK(low > 0xfffffff0u && get(TIMER0_ + TIMEHR) == 1);
    CHECK(get(TIMER0_ + TIMERAWH) == 2);
    enum { IRQ_TIMER_2 = 2 };
    enable(IRQ_TIMER_2);
    set(TIMER0_ + INTE, BIT(2));
    set(TIMER0_ + ALARM0 + 8, get(TIMER0_ + TIMERAWL) + 100);
    CHECK(get(TIMER0_ + ARMED) == BIT(2));
    run_for(98 * NH_US);
    CHECK(entered() == NO_HANDLER);
    run_for(3 * NH_US);
    CHECK(entered() == IRQ_TIMER_2 && get(TIMER0_ + ARMED) == 0);
    set(TIMER0_ + INTR, BIT(2));
    leave();
    CHECK(entered() == NO_HANDLER);
}

/* RP2040-E1: the watchdog counts two for each tick. */
TEST(watchdog_counts_twice) {
    rig_start();
    rig_fast();
    set(PSM_WDSEL, PSM_BUT_OSCILLATORS);
    set(WATCHDOG_SCRATCH(3), 0x12345678);
    set(WATCHDOG_LOAD, 2000);
    on(WATCHDOG_CTRL, BIT(30));
    run_for(900 * NH_US);
    CHECK_NEAR(get(WATCHDOG_CTRL) & 0xffffff, 200, 2);
    set(WATCHDOG_LOAD, 2000);
    run_for(990 * NH_US);
    CHECK(rig_runs() && get(WATCHDOG_REASON) == 0);
    run_for(20 * NH_US);
    CHECK(!rig_runs());
    run_for(20 * NH_MS);
    CHECK(rig_runs());
    CHECK(get(WATCHDOG_REASON) == 1 && get(WATCHDOG_SCRATCH(3)) == 0x12345678);
    CHECK_NEAR(rig_hertz(), 6e6, 1e3);
    CHECK(get(XOSC_STATUS) & BIT(31)); /* the crystal was spared */
}

int main(void) {
    RUN(starts_from_the_ring);
    RUN(runs_from_the_crystal);
    RUN(crystal_takes_its_time);
    RUN(counts_clocks);
    RUN(says_what_is_too_fast);
    RUN(timer);
    RUN(watchdog_counts_twice);
    return verdict();
}
