/* clock.c - the oscillators, the PLLs, the clocks made from them, and the counters that go by them. */
#include "rig.h"

/* What the ROM leaves: clk_sys from the ring oscillator with a divider of 2, DS 8.3 and the source of the ROM */
TEST(starts_from_the_ring) {
    rig_start();
    CHECK_NEAR(rig_hertz(), 44e6, 1e3);
    CHECK(get(CLK_SYS_SELECTED) == BIT(1) || get(CLK_SYS_SELECTED) == BIT(0));
    CHECK((get(SYSINFO_CHIP_ID) & 0xfff) == 0x927); /* the maker, DS 12.15.2 */
    CHECK(get(SIO_CPUID) == 0);
}

TEST(runs_from_the_crystal) {
    rig_start();
    rig_fast();
    CHECK_NEAR(rig_hertz(), 150e6, ROUNDED);
    set(CLK_SYS_DIV, 3u << 16 | 0x8000); /* 3.5 */
    CHECK_NEAR(rig_hertz(), 150e6 / 3.5, ROUNDED);
    /* The crystal is off by 50 millionths, and all clocks with it. */
    set(CLK_SYS_DIV, BIT(16));
    bench_stimulus(b, STIM_CLOCK_ERROR, 50e-6);
    run_for(NH_US);
    CHECK_NEAR(rig_hertz(), 150e6 * (1 + 50e-6), ROUNDED);
}

/* DS 8.2.4: STARTUP.DELAY counts 256 periods each; 0xc4 of them are 4.2 ms at 12 MHz, the number after a reset. */
TEST(crystal_takes_its_time) {
    rig_start();
    set(XOSC_CTRL, 0xaa0);
    nh_time from = bench_now(b);
    on(XOSC_CTRL, 0xfab000);
    CHECK(wait_bits(XOSC_STATUS, BIT(31), BIT(31), 10 * NH_MS));
    CHECK_NEAR((double)(bench_now(b) - from) / NH_MS, 0xc4 * 256 / 12e3, 0.01);
}

/* DS 8.1.5.1: the frequency counter gives kHz with 5 bits behind the point. */
TEST(counts_clocks) {
    rig_start();
    rig_fast();
    set(FC0_REF_KHZ, 12000);
    set(FC0_INTERVAL, 10);
    static const struct {
        uint32_t source;
        double khz;
    } rows[] = {{1, 150e3}, {2, 48e3}, {5, 12e3}, {8, 12e3}, {9, 150e3}, {10, 150e3}, {12, 48e3}};
    for (size_t i = 0; i < sizeof rows / sizeof *rows; i++) {
        set(FC0_SRC, rows[i].source);
        CHECK(wait_bits(FC0_STATUS, BIT(4), BIT(4), 10 * NH_MS));
        CHECK_NEAR(get(FC0_RESULT) / 32.0, rows[i].khz, 1);
    }
}

TEST(says_what_is_too_fast) {
    rig_start();
    rig_fast();
    set(CLK_SYS_CTRL, 0);
    set(CLK_PERI_CTRL, 0);
    set(PLL_SYS_ + 12, 4 << 16 | 2 << 12);
    set(CLK_SYS_CTRL, 1);
    expect_fault("CLK_SYS runs at 187.5 MHz");
}

/* A PLL outside its range, DS 8.6.3 */
TEST(says_what_the_pll_cannot) {
    rig_start();
    rig_fast();
    set(CLK_SYS_CTRL, 0);
    set(PLL_SYS_ + 8, 40);
    expect_fault("PLL_SYS");
}

int main(void) {
    RUN(starts_from_the_ring);
    RUN(runs_from_the_crystal);
    RUN(crystal_takes_its_time);
    RUN(counts_clocks);
    RUN(says_what_is_too_fast);
    RUN(says_what_the_pll_cannot);
    return verdict();
}
