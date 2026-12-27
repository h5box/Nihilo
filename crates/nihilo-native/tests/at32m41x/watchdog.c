/* watchdog.c - WDT with its window and WWDT. RM chapters 16 and 15. */
#include "rig.h"

#define CMD 0x40003000u
#define WDT_DIV 0x40003004u
#define RLD 0x40003008u
#define STS 0x4000300cu
#define WIN 0x40003010u
#define WWDT_CTRL 0x40002c00u
#define WWDT_CFG 0x40002c04u
#define WWDT_STS 0x40002c08u
enum { OPEN = 0x5555, FEED = 0xaaaa, GO = 0xcccc };
enum { BY_PIN = 1 << 26, BY_WDT = 1 << 29, BY_WWDT = 1 << 30, ALL_CAUSES = 0xfe << 24 };
enum { WWDTEN = 128, RLDIEN = 512 };

static bool stopped(void) {
    return !rig_runs();
}
static double resets_after(nh_time limit, uint32_t cause) {
    nh_time from = bench_now(b);
    CHECK(run_until(stopped, limit));
    double after = (double)(bench_now(b) - from) / NH_MS;
    CHECK(run_until(rig_runs, 10 * NH_MS));
    CHECK((get(CRM_CTRLSTS) & ALL_CAUSES) == (cause | BY_PIN));
    return after;
}

static void starts(uint32_t div, uint32_t rld, uint32_t win) {
    rig_start();
    bench_stimulus(b, STIM_SLOW_CLOCK, 40e3);
    set(CRM_CTRLSTS, BIT(24));
    set(CMD, GO);
    set(CMD, OPEN);
    set(WDT_DIV, div);
    set(RLD, rld);
    if (win != 0xfff)
        set(WIN, win);
    CHECK(get(STS) == (win != 0xfff ? 7 : 3));
    CHECK(wait_bits(STS, 7, 0, NH_MS));
    CHECK(get(WDT_DIV) == div && get(RLD) == rld && get(WIN) == win);
    set(CMD, FEED);
}

/* RM table 16-1 */
TEST(times) {
    static const double shortest[] = {0.1, 0.2, 0.4, 0.8, 1.6, 3.2, 6.4};
    for (uint32_t div = 0; div < 7; div++) {
        starts(div, 0, 0xfff);
        CHECK_NEAR(resets_after(NH_S, BY_WDT), shortest[div], 1e-3);
        rig_end();
        if (div > 2)
            continue;
        starts(div, 0xfff, 0xfff);
        CHECK_NEAR(resets_after(3 * NH_S, BY_WDT), 4096 * shortest[div], 1e-3);
        rig_end();
    }
}

/* Fed below the window it goes on, above it the chip starts anew. */
TEST(window) {
    enum { FULL = 99, HALF = 49 };
    starts(0, FULL, 0xfff);
    set(CMD, OPEN);
    set(WIN, HALF);
    CHECK(wait_bits(STS, 7, 0, NH_MS));
    run_for(5 * NH_MS);
    for (int i = 0; i < 5; i++) {
        set(CMD, FEED);
        run_for(5100 * NH_US); /* 51 steps of 0.1 ms: the counter stands at 48 */
    }
    set(CMD, FEED);
    run_for(4900 * NH_US);
    set(CMD, FEED);
    CHECK(resets_after(NH_MS, BY_WDT) < 0.01);
}

TEST(locked) {
    starts(0, 0xfff, 0xfff);
    set(WIN, 5);
    expect_fault("without the key");
    CHECK(get(WIN) == 0xfff);
}

static bool warned(void) {
    return entered() == 0;
}

/* RM 15.3: 4096 * 2^WWDTDIV periods of the bus from step to step, an interrupt at 0x40 and a reset below */
TEST(of_the_bus) {
    rig_start();
    rig_fast();
    set_bits(CRM_APB1EN, BIT(11));
    set(CRM_CTRLSTS, BIT(24));
    enable(0);
    set(WWDT_CFG, 0x7f | 3 << 7 | RLDIEN);
    set(WWDT_CTRL, 0x7f | WWDTEN);
    nh_time from = bench_now(b);
    CHECK(run_until(warned, 100 * NH_MS));
    CHECK_NEAR((double)(bench_now(b) - from) / NH_MS, 4096 * 8 * 63 / FAST * 1e3, 0.2);
    CHECK_NEAR(resets_after(NH_MS, BY_WWDT), 4096 * 8 / FAST * 1e3, 0.01);
}

int main(void) {
    RUN(times);
    RUN(window);
    RUN(locked);
    RUN(of_the_bus);
    return verdict();
}
